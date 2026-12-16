use std::collections::HashMap;
use std::fs::{File, OpenOptions};
use std::io::Write;
use std::path::PathBuf;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;
use tracing::{error, info, warn};
use yep_device::{BoxRect, DeviceBackend, Frame, KeyCode, MouseButton};
use yep_script::{ScriptEngine, ScriptError, ScriptHost};
use yep_vision::{
    color_ratio, find_color_bounds, match_template, sample_grid, ColorProbe, ColorRange,
    FeatureSet, MatchOptions, MatchResult, NoopOcrEngine, OcrBox, OcrEngine,
};

use crate::{ConfigStore, EventBus, GamePack, Result, YepEvent};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RunOutcome {
    pub run_id: String,
    pub pack_id: String,
    pub task_id: String,
    pub status: String,
    pub run_dir: PathBuf,
    pub error: Option<String>,
}

/// Executes Game Pack tasks against a device backend and records structured run artifacts.
pub struct TaskExecutor {
    engine: Arc<dyn ScriptEngine>,
    ocr: Arc<dyn OcrEngine>,
    config_store: ConfigStore,
    events: EventBus,
    logs_root: PathBuf,
}

impl TaskExecutor {
    pub fn new(
        engine: Arc<dyn ScriptEngine>,
        config_store: ConfigStore,
        events: EventBus,
        logs_root: impl Into<PathBuf>,
    ) -> Self {
        Self {
            engine,
            ocr: Arc::new(NoopOcrEngine),
            config_store,
            events,
            logs_root: logs_root.into(),
        }
    }

    pub fn with_ocr(mut self, ocr: Arc<dyn OcrEngine>) -> Self {
        self.ocr = ocr;
        self
    }

    pub fn events(&self) -> &EventBus {
        &self.events
    }

    pub async fn run_one_time(
        &self,
        pack: &GamePack,
        task_id: &str,
        device: Arc<dyn DeviceBackend>,
        cancel: CancellationToken,
    ) -> Result<RunOutcome> {
        let (_decl, entry_path) = pack.find_task(task_id)?;
        let meta = self.engine.inspect_task(&pack.root, &entry_path).await?;
        let config =
            self.config_store
                .load_merged(&pack.manifest.pack.id, task_id, &meta.config_schema)?;

        let run_id = format!(
            "{}-{}",
            Utc::now().format("%Y%m%dT%H%M%SZ"),
            &uuid::Uuid::new_v4().to_string()[..8]
        );
        let run_dir = self.logs_root.join("runs").join(&run_id);
        std::fs::create_dir_all(run_dir.join("screenshots"))?;

        let log_file = OpenOptions::new()
            .create(true)
            .append(true)
            .open(run_dir.join("run.log"))?;

        let features = Arc::new(
            FeatureSet::load_from_pack_dir(&pack.root).unwrap_or_else(|e| {
                warn!(pack = %pack.manifest.pack.id, error = %e, "failed to load COCO features; continuing with empty FeatureSet");
                FeatureSet::new()
            }),
        );

        let host = Arc::new(CoreScriptHost {
            run_id: run_id.clone(),
            run_dir: run_dir.clone(),
            allow_notify: pack.manifest.permissions.allow_notify,
            device,
            features,
            ocr: Arc::clone(&self.ocr),
            events: self.events.clone(),
            log_file: Mutex::new(log_file),
            last_frame: Mutex::new(None),
        });

        self.events.emit(YepEvent::TaskStarted {
            run_id: run_id.clone(),
            pack_id: pack.manifest.pack.id.clone(),
            task_id: task_id.to_string(),
        });

        let res = self
            .engine
            .run_task(&pack.root, &entry_path, config, host, cancel)
            .await;

        let outcome = match res {
            Ok(()) => {
                self.events.emit(YepEvent::TaskFinished {
                    run_id: run_id.clone(),
                    pack_id: pack.manifest.pack.id.clone(),
                    task_id: task_id.to_string(),
                });
                RunOutcome {
                    run_id,
                    pack_id: pack.manifest.pack.id.clone(),
                    task_id: task_id.to_string(),
                    status: "succeeded".to_string(),
                    run_dir: run_dir.clone(),
                    error: None,
                }
            }
            Err(err) => {
                let status = if matches!(err, ScriptError::Cancelled) {
                    "cancelled"
                } else {
                    "failed"
                };
                self.events.emit(YepEvent::TaskFailed {
                    run_id: run_id.clone(),
                    pack_id: pack.manifest.pack.id.clone(),
                    task_id: task_id.to_string(),
                    error: err.to_string(),
                });
                RunOutcome {
                    run_id,
                    pack_id: pack.manifest.pack.id.clone(),
                    task_id: task_id.to_string(),
                    status: status.to_string(),
                    run_dir: run_dir.clone(),
                    error: Some(err.to_string()),
                }
            }
        };

        let status_json = serde_json::to_string_pretty(&outcome)?;
        std::fs::write(run_dir.join("status.json"), status_json)?;
        Ok(outcome)
    }
}

struct CoreScriptHost {
    run_id: String,
    run_dir: PathBuf,
    allow_notify: bool,
    device: Arc<dyn DeviceBackend>,
    features: Arc<FeatureSet>,
    ocr: Arc<dyn OcrEngine>,
    events: EventBus,
    log_file: Mutex<File>,
    last_frame: Mutex<Option<Arc<Frame>>>,
}

impl CoreScriptHost {
    async fn cached_or_capture(&self) -> yep_script::Result<Arc<Frame>> {
        if let Some(frame) = self.last_frame.lock().unwrap().clone() {
            return Ok(frame);
        }
        self.capture_frame().await
    }
}

#[async_trait]
impl ScriptHost for CoreScriptHost {
    fn log(&self, level: &str, message: &str, data: Option<Value>) {
        match level {
            "error" => error!(run_id = %self.run_id, ?data, "{message}"),
            "warn" => warn!(run_id = %self.run_id, ?data, "{message}"),
            _ => info!(run_id = %self.run_id, level = %level, ?data, "{message}"),
        }

        if let Ok(mut file) = self.log_file.lock() {
            let line = json!({
                "ts": Utc::now().to_rfc3339(),
                "level": level,
                "message": message,
                "data": data,
            });
            let _ = writeln!(file, "{line}");
        }

        self.events.emit(YepEvent::TaskLog {
            run_id: self.run_id.clone(),
            level: level.to_string(),
            message: message.to_string(),
            data,
        });
    }

    fn draw_debug_box(&self, rect: BoxRect, label: Option<String>, color: Option<String>) {
        self.events.emit(YepEvent::DebugBox {
            run_id: self.run_id.clone(),
            rect,
            label,
            color,
        });
    }

    async fn notify(&self, message: &str) -> yep_script::Result<()> {
        if !self.allow_notify {
            self.log(
                "warn",
                "notification suppressed by pack permissions (allow_notify = false)",
                None,
            );
            return Ok(());
        }
        self.events.emit(YepEvent::Notification {
            run_id: self.run_id.clone(),
            message: message.to_string(),
        });
        Ok(())
    }

    async fn capture_frame(&self) -> yep_script::Result<Arc<Frame>> {
        let frame = self
            .device
            .capture_frame()
            .await
            .map_err(|e| ScriptError::Host(e.to_string()))?;
        *self.last_frame.lock().unwrap() = Some(Arc::clone(&frame));
        Ok(frame)
    }

    fn save_screenshot(&self, name: &str, frame: &Frame) -> yep_script::Result<String> {
        let safe_name: String = name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '-' || c == '_' {
                    c
                } else {
                    '_'
                }
            })
            .collect();
        let file_name = if safe_name.ends_with(".png") {
            safe_name
        } else {
            format!("{safe_name}.png")
        };
        let out_path = self.run_dir.join("screenshots").join(file_name);
        let bytes = frame
            .to_png_bytes()
            .map_err(|e| ScriptError::Host(e.to_string()))?;
        std::fs::write(&out_path, bytes)?;
        Ok(out_path.to_string_lossy().to_string())
    }

    async fn click(&self, x: f32, y: f32, button: MouseButton) -> yep_script::Result<()> {
        self.device
            .click(x, y, button)
            .await
            .map_err(|e| ScriptError::Host(e.to_string()))
    }

    async fn move_to(&self, x: f32, y: f32) -> yep_script::Result<()> {
        self.device
            .move_to(x, y)
            .await
            .map_err(|e| ScriptError::Host(e.to_string()))
    }

    async fn drag(
        &self,
        from: (f32, f32),
        to: (f32, f32),
        duration_ms: u64,
    ) -> yep_script::Result<()> {
        self.device
            .drag(from, to, duration_ms)
            .await
            .map_err(|e| ScriptError::Host(e.to_string()))
    }

    async fn key_tap(&self, key: KeyCode, hold_ms: u64) -> yep_script::Result<()> {
        self.device
            .key_tap(key, hold_ms)
            .await
            .map_err(|e| ScriptError::Host(e.to_string()))
    }

    async fn scroll(&self, x: f32, y: f32, delta_y: f32) -> yep_script::Result<()> {
        self.device
            .scroll(x, y, delta_y)
            .await
            .map_err(|e| ScriptError::Host(e.to_string()))
    }

    async fn find_features(
        &self,
        name: &str,
        opts: MatchOptions,
    ) -> yep_script::Result<Vec<MatchResult>> {
        let feature = self
            .features
            .get(name)
            .ok_or_else(|| ScriptError::Host(format!("feature template '{name}' not found")))?;
        let frame = self
            .device
            .capture_frame()
            .await
            .map_err(|e| ScriptError::Host(e.to_string()))?;
        Ok(match_template(&frame, feature, &opts))
    }

    async fn color_ratio(&self, region: BoxRect, range: ColorRange) -> yep_script::Result<f32> {
        let frame = self.cached_or_capture().await?;
        Ok(color_ratio(&frame, region, range))
    }

    async fn find_color_bounds(
        &self,
        range: ColorRange,
        region: Option<BoxRect>,
    ) -> yep_script::Result<Option<BoxRect>> {
        let frame = self.cached_or_capture().await?;
        Ok(find_color_bounds(&frame, region, range))
    }

    async fn sample_grid(
        &self,
        grid_box: BoxRect,
        rows: usize,
        cols: usize,
        probes: Vec<ColorProbe>,
    ) -> yep_script::Result<Vec<HashMap<String, f32>>> {
        let frame = self.cached_or_capture().await?;
        Ok(sample_grid(&frame, grid_box, rows, cols, &probes))
    }

    async fn ocr_read(&self, region: Option<BoxRect>) -> yep_script::Result<Vec<OcrBox>> {
        let frame = self
            .device
            .capture_frame()
            .await
            .map_err(|e| ScriptError::Host(e.to_string()))?;
        self.ocr
            .recognize(&frame, region)
            .await
            .map_err(|e| ScriptError::Host(e.to_string()))
    }
}
