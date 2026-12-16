use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use base64::Engine as _;
use futures_util::{SinkExt, StreamExt};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, BufReader};
use tokio::process::{Child, Command};
use tokio::sync::{oneshot, Mutex};
use tokio_tungstenite::tungstenite::Message;
use tracing::{debug, info, warn};

use crate::{
    CaptureBackend, CaptureCapabilities, DeviceError, Frame, InputBackend, InputCapabilities,
    KeyCode, MouseButton, Result,
};

/// Connection mode for the cross-platform Browser Cloud Gaming (CDP) backend.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "mode", rename_all = "snake_case")]
pub enum BrowserCdpMode {
    /// Launch a dedicated browser instance with an isolated profile (Phase 1 default).
    Launch,
    /// Attach to an already-running browser debugging endpoint, e.g. `http://127.0.0.1:9222`.
    /// Reserved in config; implementation scheduled for a subsequent milestone.
    Attach { endpoint: String },
}

impl Default for BrowserCdpMode {
    fn default() -> Self {
        Self::Launch
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BrowserCdpConfig {
    #[serde(default)]
    pub mode: BrowserCdpMode,
    /// Optional explicit path to Chromium / Chrome / Edge binary.
    pub executable_path: Option<PathBuf>,
    /// Isolated browser user-data-dir. Defaults to a per-session directory under `profiles/`.
    pub profile_dir: Option<PathBuf>,
    /// Initial URL to open when launching.
    pub initial_url: Option<String>,
    /// Fixed viewport dimensions `(width, height)` for deterministic template coordinates.
    pub viewport: (u32, u32),
    /// Run browser in `--headless=new` mode.
    pub headless: bool,
}

impl Default for BrowserCdpConfig {
    fn default() -> Self {
        Self {
            mode: BrowserCdpMode::Launch,
            executable_path: None,
            profile_dir: None,
            initial_url: Some("about:blank".to_string()),
            viewport: (1280, 720),
            headless: false,
        }
    }
}

struct CdpTransport {
    next_id: AtomicU64,
    tx: tokio::sync::mpsc::UnboundedSender<String>,
    pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value>>>>>,
}

impl CdpTransport {
    async fn connect(ws_url: &str) -> Result<Self> {
        let (ws_stream, _) = tokio_tungstenite::connect_async(ws_url)
            .await
            .map_err(|e| DeviceError::Cdp(format!("websocket connect failed ({ws_url}): {e}")))?;

        let (mut sink, mut stream) = ws_stream.split();
        let (tx, mut rx) = tokio::sync::mpsc::unbounded_channel::<String>();
        let pending: Arc<Mutex<HashMap<u64, oneshot::Sender<Result<Value>>>>> =
            Arc::new(Mutex::new(HashMap::new()));

        // Writer task
        tokio::spawn(async move {
            while let Some(payload) = rx.recv().await {
                if let Err(e) = sink.send(Message::Text(payload.into())).await {
                    warn!("cdp ws send error: {e}");
                    break;
                }
            }
        });

        // Reader task
        let pending_reader = Arc::clone(&pending);
        tokio::spawn(async move {
            while let Some(msg) = stream.next().await {
                let Ok(msg) = msg else {
                    break;
                };
                if !msg.is_text() {
                    continue;
                }
                let Ok(val) = serde_json::from_str::<Value>(msg.to_text().unwrap_or_default())
                else {
                    continue;
                };
                if let Some(id) = val.get("id").and_then(|v| v.as_u64()) {
                    let responder = pending_reader.lock().await.remove(&id);
                    if let Some(responder) = responder {
                        let res = if let Some(err) = val.get("error") {
                            Err(DeviceError::Cdp(err.to_string()))
                        } else {
                            Ok(val.get("result").cloned().unwrap_or(Value::Null))
                        };
                        let _ = responder.send(res);
                    }
                }
            }
        });

        Ok(Self {
            next_id: AtomicU64::new(1),
            tx,
            pending,
        })
    }

    async fn call(&self, method: &str, params: Value) -> Result<Value> {
        let id = self.next_id.fetch_add(1, Ordering::Relaxed);
        let (resp_tx, resp_rx) = oneshot::channel();
        self.pending.lock().await.insert(id, resp_tx);

        let payload = json!({
            "id": id,
            "method": method,
            "params": params,
        })
        .to_string();

        self.tx
            .send(payload)
            .map_err(|e| DeviceError::Cdp(format!("cdp transport closed: {e}")))?;

        tokio::time::timeout(Duration::from_secs(15), resp_rx)
            .await
            .map_err(|_| DeviceError::Cdp(format!("cdp call '{method}' timed out")))?
            .map_err(|_| DeviceError::Cdp(format!("cdp call '{method}' dropped")))?
    }
}

/// Cross-platform Browser Cloud Gaming backend using Chrome DevTools Protocol (CDP).
pub struct BrowserCdpDevice {
    viewport: (u32, u32),
    page: CdpTransport,
    child: Mutex<Option<Child>>,
}

impl BrowserCdpDevice {
    pub async fn connect(config: BrowserCdpConfig) -> Result<Self> {
        match &config.mode {
            BrowserCdpMode::Attach { endpoint } => {
                return Err(DeviceError::NotImplemented(format!(
                    "attaching to existing CDP endpoint '{endpoint}' is reserved in config and not implemented yet; use Launch mode for now"
                )));
            }
            BrowserCdpMode::Launch => {}
        }

        let bin = match config.executable_path.clone() {
            Some(p) => p,
            None => discover_browser_binary().ok_or(DeviceError::BrowserNotFound)?,
        };

        let profile_dir = config.profile_dir.clone().unwrap_or_else(|| {
            std::env::temp_dir().join(format!("yep-browser-profile-{}", uuid::Uuid::new_v4()))
        });
        std::fs::create_dir_all(&profile_dir)?;

        let (vw, vh) = config.viewport;
        let url = config
            .initial_url
            .clone()
            .unwrap_or_else(|| "about:blank".to_string());

        info!(
            browser = %bin.display(),
            profile = %profile_dir.display(),
            viewport = ?config.viewport,
            headless = config.headless,
            "launching managed browser for CDP backend"
        );

        let mut cmd = Command::new(&bin);
        cmd.arg("--remote-debugging-port=0")
            .arg(format!("--user-data-dir={}", profile_dir.display()))
            .arg("--no-first-run")
            .arg("--no-default-browser-check")
            .arg("--disable-background-timer-throttling")
            .arg("--disable-renderer-backgrounding")
            .arg(format!("--window-size={vw},{vh}"))
            .stderr(Stdio::piped())
            .stdout(Stdio::null())
            .kill_on_drop(true);

        if config.headless {
            cmd.arg("--headless=new");
        }
        cmd.arg(&url);

        let mut child = cmd
            .spawn()
            .map_err(|e| DeviceError::LaunchFailed(format!("{}: {e}", bin.display())))?;

        let stderr = child
            .stderr
            .take()
            .ok_or_else(|| DeviceError::LaunchFailed("failed to capture browser stderr".into()))?;

        let browser_ws_url = wait_for_devtools_ws_url(stderr).await?;
        debug!(ws_url = %browser_ws_url, "discovered browser devtools websocket");

        let browser_cdp = CdpTransport::connect(&browser_ws_url).await?;
        let page_ws_url = resolve_first_page_ws(&browser_cdp, &browser_ws_url).await?;
        debug!(page_ws_url = %page_ws_url, "connecting to page target");

        let page = CdpTransport::connect(&page_ws_url).await?;
        let _ = page.call("Page.enable", json!({})).await?;

        // Only force Emulation.setDeviceMetricsOverride in headless mode.
        // In a visible window, overriding device metrics fights the OS/Wayland compositor
        // and causes WebRTC/cloud-gaming pages to repeatedly resize inside the window.
        if config.headless {
            let _ = page
                .call(
                    "Emulation.setDeviceMetricsOverride",
                    json!({
                        "width": vw,
                        "height": vh,
                        "deviceScaleFactor": 1,
                        "mobile": false
                    }),
                )
                .await?;
        }

        Ok(Self {
            viewport: (vw, vh),
            page,
            child: Mutex::new(Some(child)),
        })
    }

    /// Navigate the controlled browser tab to a new URL.
    pub async fn navigate(&self, url: &str) -> Result<()> {
        self.page.call("Page.navigate", json!({ "url": url })).await?;
        Ok(())
    }

    /// Gracefully shut down the launched browser process if owned by this backend.
    pub async fn close(&self) -> Result<()> {
        if let Some(mut child) = self.child.lock().await.take() {
            let _ = child.kill().await;
        }
        Ok(())
    }

    async fn normalized_to_viewport(&self, x: f32, y: f32) -> (f64, f64) {
        let (vw, vh) = self.current_css_viewport().await;
        let px = if (0.0..=1.0).contains(&x) {
            (x as f64) * vw
        } else {
            x as f64
        };
        let py = if (0.0..=1.0).contains(&y) {
            (y as f64) * vh
        } else {
            y as f64
        };
        (px, py)
    }

    async fn current_css_viewport(&self) -> (f64, f64) {
        if let Ok(metrics) = self.page.call("Page.getLayoutMetrics", json!({})).await {
            if let Some(vp) = metrics
                .get("cssLayoutViewport")
                .or_else(|| metrics.get("layoutViewport"))
            {
                let w = vp.get("clientWidth").and_then(|v| v.as_f64()).unwrap_or(0.0);
                let h = vp.get("clientHeight").and_then(|v| v.as_f64()).unwrap_or(0.0);
                if w > 0.0 && h > 0.0 {
                    return (w, h);
                }
            }
        }
        (self.viewport.0 as f64, self.viewport.1 as f64)
    }
}

#[async_trait]
impl CaptureBackend for BrowserCdpDevice {
    fn id(&self) -> &'static str {
        "browser_cdp"
    }

    fn capabilities(&self) -> CaptureCapabilities {
        CaptureCapabilities {
            supports_background: true,
            frame_width: self.viewport.0,
            frame_height: self.viewport.1,
        }
    }

    async fn capture_frame(&self) -> Result<Arc<Frame>> {
        let res = self
            .page
            .call(
                "Page.captureScreenshot",
                json!({
                    "format": "png",
                    "fromSurface": true
                }),
            )
            .await?;

        let b64 = res
            .get("data")
            .and_then(|v| v.as_str())
            .ok_or_else(|| DeviceError::Cdp("Page.captureScreenshot missing 'data'".into()))?;

        let png_bytes = base64::engine::general_purpose::STANDARD
            .decode(b64)
            .map_err(|e| DeviceError::Image(format!("base64 decode failed: {e}")))?;

        let img = image::load_from_memory(&png_bytes)
            .map_err(|e| DeviceError::Image(e.to_string()))?
            .to_rgba8();
        let (w, h) = img.dimensions();
        Ok(Arc::new(Frame::new(w, h, img.into_raw())))
    }
}

#[async_trait]
impl InputBackend for BrowserCdpDevice {
    fn id(&self) -> &'static str {
        "browser_cdp"
    }

    fn capabilities(&self) -> InputCapabilities {
        InputCapabilities {
            supports_background: true,
            steals_focus: false,
        }
    }

    async fn click(&self, x: f32, y: f32, button: MouseButton) -> Result<()> {
        let (px, py) = self.normalized_to_viewport(x, y).await;
        let btn = match button {
            MouseButton::Left => "left",
            MouseButton::Right => "right",
            MouseButton::Middle => "middle",
        };
        self.page
            .call(
                "Input.dispatchMouseEvent",
                json!({
                    "type": "mouseMoved",
                    "x": px,
                    "y": py
                }),
            )
            .await?;
        self.page
            .call(
                "Input.dispatchMouseEvent",
                json!({
                    "type": "mousePressed",
                    "x": px,
                    "y": py,
                    "button": btn,
                    "clickCount": 1
                }),
            )
            .await?;
        self.page
            .call(
                "Input.dispatchMouseEvent",
                json!({
                    "type": "mouseReleased",
                    "x": px,
                    "y": py,
                    "button": btn,
                    "clickCount": 1
                }),
            )
            .await?;
        Ok(())
    }

    async fn move_to(&self, x: f32, y: f32) -> Result<()> {
        let (px, py) = self.normalized_to_viewport(x, y).await;
        self.page
            .call(
                "Input.dispatchMouseEvent",
                json!({
                    "type": "mouseMoved",
                    "x": px,
                    "y": py
                }),
            )
            .await?;
        Ok(())
    }

    async fn drag(&self, from: (f32, f32), to: (f32, f32), duration_ms: u64) -> Result<()> {
        let (fx, fy) = self.normalized_to_viewport(from.0, from.1).await;
        let (tx, ty) = self.normalized_to_viewport(to.0, to.1).await;
        let steps = (duration_ms / 16).clamp(4, 60);

        self.page
            .call(
                "Input.dispatchMouseEvent",
                json!({
                    "type": "mousePressed",
                    "x": fx,
                    "y": fy,
                    "button": "left",
                    "clickCount": 1
                }),
            )
            .await?;

        for i in 1..=steps {
            let t = i as f64 / steps as f64;
            let cx = fx + (tx - fx) * t;
            let cy = fy + (ty - fy) * t;
            self.page
                .call(
                    "Input.dispatchMouseEvent",
                    json!({
                        "type": "mouseMoved",
                        "x": cx,
                        "y": cy,
                        "buttons": 1
                    }),
                )
                .await?;
            tokio::time::sleep(Duration::from_millis((duration_ms / steps).max(1))).await;
        }

        self.page
            .call(
                "Input.dispatchMouseEvent",
                json!({
                    "type": "mouseReleased",
                    "x": tx,
                    "y": ty,
                    "button": "left",
                    "clickCount": 1
                }),
            )
            .await?;
        Ok(())
    }

    async fn key_tap(&self, key: KeyCode, hold_ms: u64) -> Result<()> {
        self.key_down(key.clone()).await?;
        if hold_ms > 0 {
            tokio::time::sleep(Duration::from_millis(hold_ms)).await;
        }
        self.key_up(key).await
    }

    async fn key_down(&self, key: KeyCode) -> Result<()> {
        self.page
            .call(
                "Input.dispatchKeyEvent",
                json!({
                    "type": "keyDown",
                    "key": key.0
                }),
            )
            .await?;
        Ok(())
    }

    async fn key_up(&self, key: KeyCode) -> Result<()> {
        self.page
            .call(
                "Input.dispatchKeyEvent",
                json!({
                    "type": "keyUp",
                    "key": key.0
                }),
            )
            .await?;
        Ok(())
    }

    async fn scroll(&self, x: f32, y: f32, delta_y: f32) -> Result<()> {
        let (px, py) = self.normalized_to_viewport(x, y).await;
        self.page
            .call(
                "Input.dispatchMouseEvent",
                json!({
                    "type": "mouseWheel",
                    "x": px,
                    "y": py,
                    "deltaX": 0,
                    "deltaY": delta_y
                }),
            )
            .await?;
        Ok(())
    }
}

async fn wait_for_devtools_ws_url(stderr: tokio::process::ChildStderr) -> Result<String> {
    let mut reader = BufReader::new(stderr).lines();
    let timeout = Duration::from_secs(15);

    tokio::time::timeout(timeout, async {
        while let Ok(Some(line)) = reader.next_line().await {
            if let Some(idx) = line.find("ws://") {
                return Ok(line[idx..].trim().to_string());
            }
        }
        Err(DeviceError::LaunchFailed(
            "browser exited before publishing DevTools WebSocket URL".into(),
        ))
    })
    .await
    .map_err(|_| DeviceError::LaunchFailed("timed out waiting for DevTools WebSocket URL".into()))?
}

async fn resolve_first_page_ws(browser_cdp: &CdpTransport, browser_ws_url: &str) -> Result<String> {
    // Extract ws://127.0.0.1:<port> prefix
    let prefix = browser_ws_url
        .split("/devtools/")
        .next()
        .ok_or_else(|| DeviceError::Cdp(format!("unexpected browser ws url: {browser_ws_url}")))?;

    for _ in 0..20 {
        let res = browser_cdp.call("Target.getTargets", json!({})).await?;
        if let Some(infos) = res.get("targetInfos").and_then(|v| v.as_array()) {
            if let Some(page) = infos
                .iter()
                .find(|t| t.get("type").and_then(|v| v.as_str()) == Some("page"))
            {
                if let Some(target_id) = page.get("targetId").and_then(|v| v.as_str()) {
                    return Ok(format!("{prefix}/devtools/page/{target_id}"));
                }
            }
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }

    Err(DeviceError::Cdp(
        "no page target found in launched browser".into(),
    ))
}

fn discover_browser_binary() -> Option<PathBuf> {
    #[cfg(target_os = "windows")]
    let candidates = [
        r"C:\Program Files\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
        r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
        r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
    ];

    #[cfg(not(target_os = "windows"))]
    let candidates = [
        "chromium",
        "chromium-browser",
        "google-chrome",
        "google-chrome-stable",
        "microsoft-edge",
        "brave-browser",
    ];

    for candidate in candidates {
        let p = PathBuf::from(candidate);
        if p.is_absolute() && p.exists() {
            return Some(p);
        }
        if let Some(path_var) = std::env::var_os("PATH") {
            for dir in std::env::split_paths(&path_var) {
                let full = dir.join(candidate);
                if full.is_file() {
                    return Some(full);
                }
            }
        }
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn attach_mode_returns_not_implemented() {
        let cfg = BrowserCdpConfig {
            mode: BrowserCdpMode::Attach {
                endpoint: "http://127.0.0.1:9222".to_string(),
            },
            ..Default::default()
        };
        let err = BrowserCdpDevice::connect(cfg)
            .await
            .err()
            .expect("attach mode should return NotImplemented");
        assert!(matches!(err, DeviceError::NotImplemented(_)));
    }
}
