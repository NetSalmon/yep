use std::collections::HashMap;
use std::net::SocketAddr;
use std::path::PathBuf;
use std::sync::Arc;

use axum::extract::State;
use axum::http::{HeaderMap, StatusCode};
use axum::response::IntoResponse;
use axum::routing::{get, post};
use axum::{Json, Router};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use tokio::net::TcpListener;
use tokio::sync::RwLock;
use tokio_util::sync::CancellationToken;
use tracing::info;
use yep_core::{ConfigStore, EventBus, GamePack, RunOutcome, TaskExecutor};
use yep_device::{BoxRect, DeviceBackend};
use yep_script::{ScriptEngine, YEP_SDK_DTS};
use yep_vision::{match_template, FeatureSet, MatchOptions, NoopOcrEngine, OcrEngine};

use crate::skills;

#[derive(Debug, Clone)]
pub struct McpServerConfig {
    pub pack_dir: PathBuf,
    pub logs_root: PathBuf,
    pub configs_root: PathBuf,
    /// Bind port on `127.0.0.1` (`0` picks an ephemeral port).
    pub port: u16,
    /// Optional explicit Bearer token; random UUID v4 generated when `None`.
    pub token: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ConnectionRecord {
    pub pid: u32,
    pub url: String,
    pub token: String,
    pub pack_id: String,
    pub created_at: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct TrackedRun {
    run_id: String,
    pack_id: String,
    task_id: String,
    status: String,
    run_dir: Option<PathBuf>,
    error: Option<String>,
}

struct ActiveRun {
    info: TrackedRun,
    cancel: CancellationToken,
}

/// Shared state behind the local Streamable HTTP MCP server.
pub struct McpState {
    pub token: String,
    pub pack_dir: PathBuf,
    pub logs_root: PathBuf,
    pub configs_root: PathBuf,
    pub engine: Arc<dyn ScriptEngine>,
    pub device: Arc<dyn DeviceBackend>,
    pub ocr: Arc<dyn OcrEngine>,
    pub events: EventBus,
    pack: RwLock<GamePack>,
    features: RwLock<FeatureSet>,
    runs: RwLock<HashMap<String, ActiveRun>>,
}

impl McpState {
    pub fn new(
        config: &McpServerConfig,
        engine: Arc<dyn ScriptEngine>,
        device: Arc<dyn DeviceBackend>,
        ocr: Option<Arc<dyn OcrEngine>>,
        events: EventBus,
    ) -> yep_core::Result<Arc<Self>> {
        let pack = GamePack::load(&config.pack_dir)?;
        let features = FeatureSet::load_from_pack_dir(&pack.root).unwrap_or_default();
        let token = config
            .token
            .clone()
            .unwrap_or_else(|| uuid::Uuid::new_v4().to_string());

        Ok(Arc::new(Self {
            token,
            pack_dir: config.pack_dir.clone(),
            logs_root: config.logs_root.clone(),
            configs_root: config.configs_root.clone(),
            engine,
            device,
            ocr: ocr.unwrap_or_else(|| Arc::new(NoopOcrEngine)),
            events,
            pack: RwLock::new(pack),
            features: RwLock::new(features),
            runs: RwLock::new(HashMap::new()),
        }))
    }
}

pub fn build_router(state: Arc<McpState>) -> Router {
    Router::new()
        .route("/health", get(|| async { Json(json!({ "ok": true })) }))
        .route("/mcp", post(handle_mcp_rpc))
        .with_state(state)
}

/// Start the localhost-only MCP server and write connection metadata to `logs/mcp/connections/<pid>-<port>.json`.
pub async fn serve_mcp(
    config: McpServerConfig,
    engine: Arc<dyn ScriptEngine>,
    device: Arc<dyn DeviceBackend>,
    ocr: Option<Arc<dyn OcrEngine>>,
    events: EventBus,
    shutdown: CancellationToken,
) -> yep_core::Result<ConnectionRecord> {
    let state = McpState::new(&config, engine, device, ocr, events)?;
    let addr = SocketAddr::from(([127, 0, 0, 1], config.port));
    let listener = TcpListener::bind(addr).await?;
    let local_addr = listener.local_addr()?;

    let pack_id = state.pack.read().await.manifest.pack.id.clone();
    let record = ConnectionRecord {
        pid: std::process::id(),
        url: format!("http://127.0.0.1:{}/mcp", local_addr.port()),
        token: state.token.clone(),
        pack_id,
        created_at: Utc::now().to_rfc3339(),
    };

    let conn_dir = config.logs_root.join("mcp/connections");
    std::fs::create_dir_all(&conn_dir)?;
    let conn_file = conn_dir.join(format!("{}-{}.json", record.pid, local_addr.port()));
    std::fs::write(&conn_file, serde_json::to_string_pretty(&record)?)?;

    info!(
        url = %record.url,
        connection_file = %conn_file.display(),
        "yep MCP server listening on localhost"
    );

    let app = build_router(state);
    axum::serve(listener, app)
        .with_graceful_shutdown(async move {
            shutdown.cancelled().await;
            let _ = std::fs::remove_file(&conn_file);
        })
        .await?;

    Ok(record)
}

#[derive(Debug, Deserialize)]
struct JsonRpcRequest {
    #[allow(dead_code)]
    jsonrpc: Option<String>,
    id: Option<Value>,
    method: String,
    #[serde(default)]
    params: Value,
}

async fn handle_mcp_rpc(
    State(state): State<Arc<McpState>>,
    headers: HeaderMap,
    Json(req): Json<JsonRpcRequest>,
) -> impl IntoResponse {
    // Verify Bearer token
    let expected = format!("Bearer {}", state.token);
    let auth_ok = headers
        .get("authorization")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|h| h == expected);

    if !auth_ok {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({
                "jsonrpc": "2.0",
                "id": req.id,
                "error": { "code": -32001, "message": "unauthorized: invalid or missing Bearer token" }
            })),
        );
    }

    let id = req.id.clone().unwrap_or(Value::Null);
    let result = match req.method.as_str() {
        "initialize" => Ok(json!({
            "protocolVersion": "2025-03-26",
            "capabilities": {
                "tools": {}
            },
            "serverInfo": {
                "name": "yep-mcp",
                "version": env!("CARGO_PKG_VERSION")
            }
        })),
        "notifications/initialized" => return (StatusCode::ACCEPTED, Json(json!({}))),
        "tools/list" => Ok(json!({ "tools": tool_definitions() })),
        "tools/call" => handle_tool_call(state, req.params).await,
        other => Err((-32601, format!("method not found: {other}"))),
    };

    match result {
        Ok(res) => (
            StatusCode::OK,
            Json(json!({
                "jsonrpc": "2.0",
                "id": id,
                "result": res
            })),
        ),
        Err((code, msg)) => (
            StatusCode::OK,
            Json(json!({
                "jsonrpc": "2.0",
                "id": id,
                "error": { "code": code, "message": msg }
            })),
        ),
    }
}

async fn handle_tool_call(
    state: Arc<McpState>,
    params: Value,
) -> std::result::Result<Value, (i32, String)> {
    let name = params
        .get("name")
        .and_then(|v| v.as_str())
        .ok_or((-32602, "missing tool 'name'".to_string()))?;
    let args = params
        .get("arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));

    let outcome = match name {
        "list_skills" => Ok(json!(skills::list_skills())),
        "get_skill" => {
            let skill_name = args
                .get("name")
                .and_then(|v| v.as_str())
                .unwrap_or_default();
            match skills::get_skill(skill_name) {
                Some(content) => Ok(json!({ "name": skill_name, "content": content })),
                None => Err(format!("unknown skill '{skill_name}'")),
            }
        }
        "get_api_types" => Ok(json!({ "file": "yep.d.ts", "content": YEP_SDK_DTS })),
        "list_tasks" => tool_list_tasks(&state).await,
        "screenshot" => tool_screenshot(&state, &args).await,
        "test_match" => tool_test_match(&state, &args).await,
        "test_ocr" => tool_test_ocr(&state, &args).await,
        "run_task" => tool_run_task(Arc::clone(&state), &args).await,
        "get_run_status" => tool_get_run_status(&state, &args).await,
        "stop_task" => tool_stop_task(&state, &args).await,
        "reload_pack" => tool_reload_pack(&state).await,
        other => Err(format!("unknown tool '{other}'")),
    };

    match outcome {
        Ok(payload) => Ok(json!({
            "content": [{
                "type": "text",
                "text": serde_json::to_string_pretty(&payload).unwrap_or_else(|_| payload.to_string())
            }],
            "isError": false
        })),
        Err(err_msg) => Ok(json!({
            "content": [{
                "type": "text",
                "text": err_msg
            }],
            "isError": true
        })),
    }
}

async fn tool_list_tasks(state: &McpState) -> std::result::Result<Value, String> {
    let pack = state.pack.read().await.clone();
    let mut items = Vec::new();
    for decl in &pack.manifest.tasks {
        let entry = pack.root.join(&decl.entry);
        let abs_entry = entry.canonicalize().unwrap_or(entry);
        let meta = state
            .engine
            .inspect_task(&pack.root, &abs_entry)
            .await
            .map_err(|e| e.to_string())?;
        items.push(json!({
            "id": decl.id,
            "kind": decl.kind,
            "name": meta.name,
            "description": meta.description,
            "entry": abs_entry.to_string_lossy(),
            "config_schema": meta.config_schema,
        }));
    }
    Ok(json!({
        "pack_id": pack.manifest.pack.id,
        "pack_root": pack.root.to_string_lossy(),
        "features": state.features.read().await.names(),
        "tasks": items,
    }))
}

async fn tool_screenshot(state: &McpState, args: &Value) -> std::result::Result<Value, String> {
    let frame = state
        .device
        .capture_frame()
        .await
        .map_err(|e| e.to_string())?;
    let name = args
        .get("name")
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string())
        .unwrap_or_else(|| format!("shot-{}", Utc::now().format("%Y%m%dT%H%M%S")));

    let out_dir = state.logs_root.join("mcp/screenshots");
    std::fs::create_dir_all(&out_dir).map_err(|e| e.to_string())?;
    let out_path = out_dir.join(format!("{name}.png"));
    let png = frame.to_png_bytes().map_err(|e| e.to_string())?;
    std::fs::write(&out_path, png).map_err(|e| e.to_string())?;

    Ok(json!({
        "path": out_path.to_string_lossy(),
        "width": frame.width,
        "height": frame.height,
        "timestamp_ms": frame.timestamp_ms,
    }))
}

async fn tool_test_match(state: &McpState, args: &Value) -> std::result::Result<Value, String> {
    let feature_name = args
        .get("feature")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "missing required argument 'feature'".to_string())?;
    let threshold = args
        .get("threshold")
        .and_then(|v| v.as_f64())
        .unwrap_or(0.85) as f32;
    let region = args
        .get("region")
        .and_then(|v| serde_json::from_value::<BoxRect>(v.clone()).ok());

    let feature = state
        .features
        .read()
        .await
        .get(feature_name)
        .cloned()
        .ok_or_else(|| format!("feature '{feature_name}' not found in loaded COCO assets"))?;

    let frame = state
        .device
        .capture_frame()
        .await
        .map_err(|e| e.to_string())?;
    let hits = match_template(
        &frame,
        &feature,
        &MatchOptions {
            threshold,
            region,
            ..Default::default()
        },
    );

    Ok(json!({
        "feature": feature_name,
        "frame_size": [frame.width, frame.height],
        "matches": hits,
    }))
}

async fn tool_test_ocr(state: &McpState, args: &Value) -> std::result::Result<Value, String> {
    let region = args
        .get("region")
        .and_then(|v| serde_json::from_value::<BoxRect>(v.clone()).ok());
    let frame = state
        .device
        .capture_frame()
        .await
        .map_err(|e| e.to_string())?;
    let boxes = state
        .ocr
        .recognize(&frame, region)
        .await
        .map_err(|e| e.to_string())?;
    Ok(json!({
        "engine": state.ocr.id(),
        "boxes": boxes,
    }))
}

async fn tool_run_task(state: Arc<McpState>, args: &Value) -> std::result::Result<Value, String> {
    let task_id = args
        .get("task_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "missing required argument 'task_id'".to_string())?
        .to_string();

    let pack = state.pack.read().await.clone();
    // Validate task exists before spawning
    let _ = pack.find_task(&task_id).map_err(|e| e.to_string())?;

    let run_id = format!(
        "mcp-{}-{}",
        Utc::now().format("%Y%m%dT%H%M%SZ"),
        &uuid::Uuid::new_v4().to_string()[..8]
    );
    let cancel = CancellationToken::new();

    {
        let mut runs = state.runs.write().await;
        runs.insert(
            run_id.clone(),
            ActiveRun {
                info: TrackedRun {
                    run_id: run_id.clone(),
                    pack_id: pack.manifest.pack.id.clone(),
                    task_id: task_id.clone(),
                    status: "running".to_string(),
                    run_dir: None,
                    error: None,
                },
                cancel: cancel.clone(),
            },
        );
    }

    let state_bg = Arc::clone(&state);
    let run_id_bg = run_id.clone();
    let task_id_bg = task_id.clone();
    tokio::spawn(async move {
        let executor = TaskExecutor::new(
            Arc::clone(&state_bg.engine),
            ConfigStore::new(&state_bg.configs_root),
            state_bg.events.clone(),
            state_bg.logs_root.join("mcp"),
        )
        .with_ocr(Arc::clone(&state_bg.ocr));

        let res = executor
            .run_one_time(&pack, &task_id_bg, Arc::clone(&state_bg.device), cancel)
            .await;

        let mut runs = state_bg.runs.write().await;
        if let Some(active) = runs.get_mut(&run_id_bg) {
            match res {
                Ok(RunOutcome {
                    status,
                    run_dir,
                    error,
                    ..
                }) => {
                    active.info.status = status;
                    active.info.run_dir = Some(run_dir);
                    active.info.error = error;
                }
                Err(e) => {
                    active.info.status = "failed".to_string();
                    active.info.error = Some(e.to_string());
                }
            }
        }
    });

    Ok(json!({
        "run_id": run_id,
        "task_id": task_id,
        "status": "running",
    }))
}

async fn tool_get_run_status(
    state: &McpState,
    args: &Value,
) -> std::result::Result<Value, String> {
    let run_id = args
        .get("run_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "missing required argument 'run_id'".to_string())?;
    let runs = state.runs.read().await;
    let active = runs
        .get(run_id)
        .ok_or_else(|| format!("unknown run_id '{run_id}'"))?;
    Ok(serde_json::to_value(&active.info).unwrap())
}

async fn tool_stop_task(state: &McpState, args: &Value) -> std::result::Result<Value, String> {
    let run_id = args
        .get("run_id")
        .and_then(|v| v.as_str())
        .ok_or_else(|| "missing required argument 'run_id'".to_string())?;
    let runs = state.runs.read().await;
    let active = runs
        .get(run_id)
        .ok_or_else(|| format!("unknown run_id '{run_id}'"))?;
    active.cancel.cancel();
    Ok(json!({ "run_id": run_id, "cancelled": true }))
}

async fn tool_reload_pack(state: &McpState) -> std::result::Result<Value, String> {
    let reloaded_pack = GamePack::load(&state.pack_dir).map_err(|e| e.to_string())?;
    let reloaded_features =
        FeatureSet::load_from_pack_dir(&reloaded_pack.root).map_err(|e| e.to_string())?;

    let feature_names = reloaded_features.names();
    let task_ids: Vec<String> = reloaded_pack
        .manifest
        .tasks
        .iter()
        .map(|t| t.id.clone())
        .collect();

    *state.pack.write().await = reloaded_pack;
    *state.features.write().await = reloaded_features;

    Ok(json!({
        "reloaded": true,
        "tasks": task_ids,
        "features": feature_names,
    }))
}

fn tool_definitions() -> Value {
    json!([
        {
            "name": "list_skills",
            "description": "List built-in yep agent development skills",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "get_skill",
            "description": "Read a built-in yep development skill by name",
            "inputSchema": {
                "type": "object",
                "properties": { "name": { "type": "string" } },
                "required": ["name"]
            }
        },
        {
            "name": "get_api_types",
            "description": "Return exact yep.d.ts TypeScript SDK declarations for writing tasks",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "list_tasks",
            "description": "List registered tasks, their .ts source paths, config schemas, and loaded COCO features",
            "inputSchema": { "type": "object", "properties": {} }
        },
        {
            "name": "screenshot",
            "description": "Capture a live screenshot from the configured target and save as PNG",
            "inputSchema": {
                "type": "object",
                "properties": { "name": { "type": "string" } }
            }
        },
        {
            "name": "test_match",
            "description": "Run COCO template matching for a named feature against the live frame",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "feature": { "type": "string" },
                    "threshold": { "type": "number" },
                    "region": {
                        "type": "object",
                        "properties": {
                            "x": { "type": "number" },
                            "y": { "type": "number" },
                            "width": { "type": "number" },
                            "height": { "type": "number" }
                        }
                    }
                },
                "required": ["feature"]
            }
        },
        {
            "name": "test_ocr",
            "description": "Run OCR against the live frame or an optional normalized region",
            "inputSchema": {
                "type": "object",
                "properties": {
                    "region": {
                        "type": "object",
                        "properties": {
                            "x": { "type": "number" },
                            "y": { "type": "number" },
                            "width": { "type": "number" },
                            "height": { "type": "number" }
                        }
                    }
                }
            }
        },
        {
            "name": "run_task",
            "description": "Start executing a registered task asynchronously and return run_id",
            "inputSchema": {
                "type": "object",
                "properties": { "task_id": { "type": "string" } },
                "required": ["task_id"]
            }
        },
        {
            "name": "get_run_status",
            "description": "Query status, run_dir, and error of a task run by run_id",
            "inputSchema": {
                "type": "object",
                "properties": { "run_id": { "type": "string" } },
                "required": ["run_id"]
            }
        },
        {
            "name": "stop_task",
            "description": "Cancel a running task by run_id",
            "inputSchema": {
                "type": "object",
                "properties": { "run_id": { "type": "string" } },
                "required": ["run_id"]
            }
        },
        {
            "name": "reload_pack",
            "description": "Hot-reload pack.toml, COCO templates, and TypeScript tasks without restarting",
            "inputSchema": { "type": "object", "properties": {} }
        }
    ])
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use axum::body::Body;
    use axum::http::Request;
    use http_body_util::BodyExt;
    use tower::ServiceExt;
    use yep_device::MockDevice;
    use yep_script::QuickJsEngine;

    use super::*;

    async fn post_rpc(app: &Router, token: Option<&str>, body: Value) -> (StatusCode, Value) {
        let mut builder = Request::builder()
            .method("POST")
            .uri("/mcp")
            .header("content-type", "application/json");
        if let Some(t) = token {
            builder = builder.header("authorization", format!("Bearer {t}"));
        }
        let req = builder.body(Body::from(body.to_string())).unwrap();
        let resp = app.clone().oneshot(req).await.unwrap();
        let status = resp.status();
        let bytes = resp.into_body().collect().await.unwrap().to_bytes();
        let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        (status, json)
    }

    #[tokio::test]
    async fn mcp_vibe_coding_loop_over_http() {
        let manifest_dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
        let pack_dir = manifest_dir
            .join("../..")
            .join("packs/demo-browser")
            .canonicalize()
            .unwrap();
        let tmp = std::env::temp_dir().join(format!("yep-mcp-test-{}", uuid::Uuid::new_v4()));

        let cfg = McpServerConfig {
            pack_dir,
            logs_root: tmp.join("logs"),
            configs_root: tmp.join("configs"),
            port: 0,
            token: Some("secret-token".to_string()),
        };

        let state = McpState::new(
            &cfg,
            Arc::new(QuickJsEngine::new()),
            Arc::new(MockDevice::new(1280, 720)),
            None,
            EventBus::default(),
        )
        .unwrap();
        let app = build_router(state);

        // 1. Unauthorized rejected
        let (st, _) = post_rpc(&app, None, json!({ "id": 1, "method": "tools/list" })).await;
        assert_eq!(st, StatusCode::UNAUTHORIZED);

        // 2. initialize + tools/list + get_api_types
        let (st, res) = post_rpc(
            &app,
            Some("secret-token"),
            json!({ "id": 1, "method": "initialize" }),
        )
        .await;
        assert_eq!(st, StatusCode::OK);
        assert_eq!(res["result"]["serverInfo"]["name"], "yep-mcp");

        let (_, res) = post_rpc(
            &app,
            Some("secret-token"),
            json!({
                "id": 2,
                "method": "tools/call",
                "params": { "name": "get_api_types", "arguments": {} }
            }),
        )
        .await;
        assert_eq!(res["result"]["isError"], false);
        assert!(res["result"]["content"][0]["text"]
            .as_str()
            .unwrap()
            .contains("defineTask"));

        // 3. screenshot
        let (_, res) = post_rpc(
            &app,
            Some("secret-token"),
            json!({
                "id": 3,
                "method": "tools/call",
                "params": { "name": "screenshot", "arguments": { "name": "check" } }
            }),
        )
        .await;
        assert_eq!(res["result"]["isError"], false);
        let shot_payload: Value =
            serde_json::from_str(res["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        assert!(PathBuf::from(shot_payload["path"].as_str().unwrap()).is_file());

        // 4. run_task + poll get_run_status
        let (_, res) = post_rpc(
            &app,
            Some("secret-token"),
            json!({
                "id": 4,
                "method": "tools/call",
                "params": { "name": "run_task", "arguments": { "task_id": "smoke" } }
            }),
        )
        .await;
        let run_payload: Value =
            serde_json::from_str(res["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
        let run_id = run_payload["run_id"].as_str().unwrap().to_string();

        let mut final_status = String::new();
        for _ in 0..40 {
            tokio::time::sleep(Duration::from_millis(25)).await;
            let (_, st_res) = post_rpc(
                &app,
                Some("secret-token"),
                json!({
                    "id": 5,
                    "method": "tools/call",
                    "params": { "name": "get_run_status", "arguments": { "run_id": run_id } }
                }),
            )
            .await;
            let status_json: Value =
                serde_json::from_str(st_res["result"]["content"][0]["text"].as_str().unwrap())
                    .unwrap();
            final_status = status_json["status"].as_str().unwrap().to_string();
            if final_status != "running" {
                break;
            }
        }
        assert_eq!(final_status, "succeeded");

        // 5. reload_pack
        let (_, res) = post_rpc(
            &app,
            Some("secret-token"),
            json!({
                "id": 6,
                "method": "tools/call",
                "params": { "name": "reload_pack", "arguments": {} }
            }),
        )
        .await;
        assert_eq!(res["result"]["isError"], false);

        let _ = std::fs::remove_dir_all(&tmp);
    }
}
