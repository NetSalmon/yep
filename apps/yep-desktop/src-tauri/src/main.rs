#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

use std::path::PathBuf;
use std::sync::Arc;

use base64::Engine as _;
use serde::{Deserialize, Serialize};
use serde_json::Value;
use tauri::{AppHandle, Emitter, State};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;
use yep_core::{ConfigStore, EventBus, GamePack, TaskExecutor, TaskKind, TriggerRunner};
use yep_device::{
    BrowserCdpConfig, BrowserCdpDevice, DeviceBackend, MockDevice, WindowsWindowConfig,
    WindowsWindowDevice,
};
use yep_mcp::{serve_mcp, McpServerConfig};
use yep_script::{QuickJsEngine, ScriptEngine};
use yep_vision::FeatureSet;

struct DesktopState {
    engine: Arc<dyn ScriptEngine>,
    events: EventBus,
    configs_root: PathBuf,
    logs_root: PathBuf,
    active_task_cancel: Mutex<Option<CancellationToken>>,
    mcp_shutdown: Mutex<Option<CancellationToken>>,
}

#[derive(Debug, Serialize)]
struct PackSummaryDto {
    id: String,
    name: String,
    version: String,
    description: Option<String>,
    root: String,
    preferred_targets: Vec<String>,
    reference_resolution: [u32; 2],
    task_count: usize,
}

#[derive(Debug, Serialize)]
struct TaskInspectDto {
    id: String,
    kind: TaskKind,
    name: String,
    description: Option<String>,
    entry: String,
    config_schema: Value,
    current_config: Value,
}

#[derive(Debug, Serialize)]
struct PackDetailDto {
    summary: PackSummaryDto,
    features: Vec<String>,
    tasks: Vec<TaskInspectDto>,
}

#[derive(Debug, Serialize)]
struct PreviewFrameDto {
    width: u32,
    height: u32,
    png_base64: String,
}

#[derive(Debug, Deserialize)]
struct RunTaskRequest {
    pack_dir: String,
    task_id: String,
    backend: String,
    headless: bool,
}

#[tauri::command]
async fn list_packs(packs_dir: Option<String>) -> Result<Vec<PackSummaryDto>, String> {
    let dir = PathBuf::from(packs_dir.unwrap_or_else(|| "packs".to_string()));
    let packs = GamePack::discover_in(&dir).map_err(|e| e.to_string())?;
    Ok(packs.into_iter().map(pack_to_summary).collect())
}

#[tauri::command]
async fn inspect_pack(
    state: State<'_, DesktopState>,
    pack_dir: String,
) -> Result<PackDetailDto, String> {
    let pack = GamePack::load(&pack_dir).map_err(|e| e.to_string())?;
    let features = FeatureSet::load_from_pack_dir(&pack.root)
        .unwrap_or_default()
        .names();
    let store = ConfigStore::new(&state.configs_root);

    let mut tasks = Vec::new();
    for decl in &pack.manifest.tasks {
        let entry = pack.root.join(&decl.entry);
        let meta = state
            .engine
            .inspect_task(&pack.root, &entry)
            .await
            .map_err(|e| e.to_string())?;
        let current_config = store
            .load_merged(&pack.manifest.pack.id, &decl.id, &meta.config_schema)
            .map_err(|e| e.to_string())?;
        tasks.push(TaskInspectDto {
            id: decl.id.clone(),
            kind: decl.kind,
            name: meta.name,
            description: meta.description,
            entry: entry.to_string_lossy().to_string(),
            config_schema: meta.config_schema,
            current_config,
        });
    }

    Ok(PackDetailDto {
        summary: pack_to_summary(pack),
        features,
        tasks,
    })
}

#[tauri::command]
async fn save_task_config(
    state: State<'_, DesktopState>,
    pack_id: String,
    task_id: String,
    config: Value,
) -> Result<(), String> {
    let store = ConfigStore::new(&state.configs_root);
    store
        .save(&pack_id, &task_id, &config)
        .map_err(|e| e.to_string())
}

#[tauri::command]
async fn run_task(
    app: AppHandle,
    state: State<'_, DesktopState>,
    req: RunTaskRequest,
) -> Result<String, String> {
    let pack = GamePack::load(&req.pack_dir).map_err(|e| e.to_string())?;
    let device = create_device(&pack, &req.backend, req.headless).await?;

    let cancel = CancellationToken::new();
    {
        let mut guard = state.active_task_cancel.lock().await;
        if let Some(prev) = guard.take() {
            prev.cancel();
        }
        *guard = Some(cancel.clone());
    }

    // Bridge EventBus -> Tauri WebView events
    let mut rx = state.events.subscribe();
    let app_events = app.clone();
    let forwarder = tokio::spawn(async move {
        while let Ok(ev) = rx.recv().await {
            let _ = app_events.emit("yep-event", &ev);
        }
    });

    let executor = TaskExecutor::new(
        Arc::clone(&state.engine),
        ConfigStore::new(&state.configs_root),
        state.events.clone(),
        &state.logs_root,
    );

    let (decl, _) = pack.find_task(&req.task_id).map_err(|e| e.to_string())?;
    let status = if decl.kind == TaskKind::Trigger {
        let summary = TriggerRunner::new(&executor)
            .run_loop(&pack, &req.task_id, device, cancel)
            .await
            .map_err(|e| e.to_string())?;
        format!("trigger stopped after {} ticks", summary.ticks)
    } else {
        let outcome = executor
            .run_one_time(&pack, &req.task_id, device, cancel)
            .await
            .map_err(|e| e.to_string())?;
        outcome.status
    };

    forwarder.abort();
    Ok(status)
}

#[tauri::command]
async fn stop_task(state: State<'_, DesktopState>) -> Result<bool, String> {
    let mut guard = state.active_task_cancel.lock().await;
    if let Some(cancel) = guard.take() {
        cancel.cancel();
        Ok(true)
    } else {
        Ok(false)
    }
}

#[tauri::command]
async fn capture_preview(
    pack_dir: String,
    backend: String,
    headless: bool,
) -> Result<PreviewFrameDto, String> {
    let pack = GamePack::load(&pack_dir).map_err(|e| e.to_string())?;
    let device = create_device(&pack, &backend, headless).await?;
    let frame = device.capture_frame().await.map_err(|e| e.to_string())?;
    let png = frame.to_png_bytes().map_err(|e| e.to_string())?;
    Ok(PreviewFrameDto {
        width: frame.width,
        height: frame.height,
        png_base64: base64::engine::general_purpose::STANDARD.encode(png),
    })
}

#[tauri::command]
async fn toggle_mcp(
    state: State<'_, DesktopState>,
    pack_dir: String,
    enable: bool,
    backend: String,
) -> Result<String, String> {
    let mut guard = state.mcp_shutdown.lock().await;
    if !enable {
        if let Some(token) = guard.take() {
            token.cancel();
        }
        return Ok("stopped".to_string());
    }

    if guard.is_some() {
        return Ok("already_running".to_string());
    }

    let pack = GamePack::load(&pack_dir).map_err(|e| e.to_string())?;
    let device = create_device(&pack, &backend, true).await?;
    let shutdown = CancellationToken::new();
    *guard = Some(shutdown.clone());

    let cfg = McpServerConfig {
        pack_dir: PathBuf::from(&pack_dir),
        logs_root: state.logs_root.clone(),
        configs_root: state.configs_root.clone(),
        port: 0,
        token: None,
    };
    let engine = Arc::clone(&state.engine);
    let events = state.events.clone();
    tokio::spawn(async move {
        let _ = serve_mcp(cfg, engine, device, None, events, shutdown).await;
    });

    Ok("started (see logs/mcp/connections/)".to_string())
}

async fn create_device(
    pack: &GamePack,
    backend: &str,
    headless: bool,
) -> Result<Arc<dyn DeviceBackend>, String> {
    let [ref_w, ref_h] = pack.manifest.target.reference_resolution;
    match backend {
        "mock" => Ok(Arc::new(MockDevice::new(ref_w, ref_h))),
        "windows" => {
            let win_target = pack
                .manifest
                .target
                .windows_window
                .clone()
                .unwrap_or_default();
            let cfg = WindowsWindowConfig {
                process_names: win_target.process_names,
                title_contains: win_target.title_regex,
                ..Default::default()
            };
            let dev = WindowsWindowDevice::connect(cfg).map_err(|e| e.to_string())?;
            Ok(Arc::new(dev))
        }
        _ => {
            let cdp_target = pack
                .manifest
                .target
                .browser_cdp
                .clone()
                .unwrap_or_default();
            let cfg = BrowserCdpConfig {
                mode: cdp_target.cdp_mode(),
                initial_url: cdp_target.initial_url,
                viewport: (ref_w, ref_h),
                headless,
                profile_dir: Some(PathBuf::from("profiles").join(&pack.manifest.pack.id)),
                ..Default::default()
            };
            let dev = BrowserCdpDevice::connect(cfg)
                .await
                .map_err(|e| e.to_string())?;
            Ok(Arc::new(dev))
        }
    }
}

fn pack_to_summary(pack: GamePack) -> PackSummaryDto {
    PackSummaryDto {
        id: pack.manifest.pack.id,
        name: pack.manifest.pack.name,
        version: pack.manifest.pack.version,
        description: pack.manifest.pack.description,
        root: pack.root.to_string_lossy().to_string(),
        preferred_targets: pack.manifest.target.preferred,
        reference_resolution: pack.manifest.target.reference_resolution,
        task_count: pack.manifest.tasks.len(),
    }
}

fn main() {
    tracing_subscriber::fmt::init();

    let state = DesktopState {
        engine: Arc::new(QuickJsEngine::new()),
        events: EventBus::default(),
        configs_root: PathBuf::from("configs"),
        logs_root: PathBuf::from("logs"),
        active_task_cancel: Mutex::new(None),
        mcp_shutdown: Mutex::new(None),
    };

    tauri::Builder::default()
        .manage(state)
        .invoke_handler(tauri::generate_handler![
            list_packs,
            inspect_pack,
            save_task_config,
            run_task,
            stop_task,
            capture_preview,
            toggle_mcp,
        ])
        .run(tauri::generate_context!())
        .expect("error while running yep desktop application");
}
