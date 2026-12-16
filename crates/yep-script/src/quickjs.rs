use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use async_trait::async_trait;
use rquickjs::function::Async;
use rquickjs::loader::{ImportAttributes, Loader, Resolver};
use rquickjs::{
    AsyncContext, AsyncRuntime, CatchResultExt, CaughtError, Ctx, Error as JsError, Function,
    Module, Object, Promise,
};
use serde_json::{json, Value};
use tokio_util::sync::CancellationToken;
use yep_device::{BoxRect, KeyCode, MouseButton};
use yep_vision::{ColorProbe, ColorRange, MatchOptions};

use crate::{transpile_ts, Result, ScriptEngine, ScriptError, ScriptHost, TaskMetadata};

const YEP_BUILTIN_MODULE: &str = r#"
export class Box {
  constructor(x, y, width, height) {
    this.x = x;
    this.y = y;
    this.width = width;
    this.height = height;
  }
  static normalized(x, y, width, height) {
    return new Box(x, y, width, height);
  }
  static fromPixels(x, y, width, height, frameWidth, frameHeight) {
    const fw = Math.max(1, frameWidth);
    const fh = Math.max(1, frameHeight);
    return new Box(x / fw, y / fh, width / fw, height / fh);
  }
  center() {
    return [this.x + this.width * 0.5, this.y + this.height * 0.5];
  }
}

export function defineTask(def) {
  return def;
}
"#;

struct PackResolver {
    pack_root: PathBuf,
}

impl Resolver for PackResolver {
    fn resolve<'js>(
        &mut self,
        _ctx: &Ctx<'js>,
        base: &str,
        name: &str,
        _attributes: Option<ImportAttributes<'js>>,
    ) -> rquickjs::Result<String> {
        if name == "yep" {
            return Ok("yep".to_string());
        }

        let base_dir = if base.is_empty() || base == "<entry>" {
            self.pack_root.clone()
        } else {
            Path::new(base)
                .parent()
                .map(|p| p.to_path_buf())
                .unwrap_or_else(|| self.pack_root.clone())
        };

        let raw = if Path::new(name).is_absolute() {
            PathBuf::from(name)
        } else {
            base_dir.join(name)
        };

        let candidate = resolve_with_extensions(&raw).ok_or_else(|| {
            JsError::new_resolving_message(base, name, "module file not found in game pack")
        })?;

        let canonical_root = self
            .pack_root
            .canonicalize()
            .unwrap_or_else(|_| self.pack_root.clone());
        let canonical_file = candidate.canonicalize().unwrap_or(candidate);

        if !canonical_file.starts_with(&canonical_root) {
            return Err(JsError::new_resolving_message(
                base,
                name,
                "module import escapes game pack root directory",
            ));
        }

        Ok(canonical_file.to_string_lossy().to_string())
    }
}

fn resolve_with_extensions(path: &Path) -> Option<PathBuf> {
    if path.is_file() {
        return Some(path.to_path_buf());
    }
    for ext in ["ts", "js", "mjs"] {
        let p = path.with_extension(ext);
        if p.is_file() {
            return Some(p);
        }
    }
    for idx in ["index.ts", "index.js"] {
        let p = path.join(idx);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

struct PackLoader;

impl Loader for PackLoader {
    fn load<'js>(
        &mut self,
        ctx: &Ctx<'js>,
        name: &str,
        _attributes: Option<ImportAttributes<'js>>,
    ) -> rquickjs::Result<Module<'js>> {
        if name == "yep" {
            return Module::declare(ctx.clone(), "yep", YEP_BUILTIN_MODULE);
        }
        let path = Path::new(name);
        let source = std::fs::read_to_string(path)
            .map_err(|e| JsError::new_loading_message(name, e.to_string()))?;
        let js = transpile_ts(path, &source)
            .map_err(|e| JsError::new_loading_message(name, e.to_string()))?;
        Module::declare(ctx.clone(), name, js)
    }
}

/// Default Rust-embedded JavaScript/TypeScript engine powered by QuickJS + OXC.
#[derive(Debug, Default)]
pub struct QuickJsEngine;

impl QuickJsEngine {
    pub fn new() -> Self {
        Self
    }
}

#[async_trait]
impl ScriptEngine for QuickJsEngine {
    fn id(&self) -> &'static str {
        "quickjs"
    }

    async fn inspect_task(&self, pack_root: &Path, entry: &Path) -> Result<TaskMetadata> {
        let runtime = AsyncRuntime::new().map_err(map_js_err)?;
        runtime
            .set_loader(
                PackResolver {
                    pack_root: pack_root.to_path_buf(),
                },
                PackLoader,
            )
            .await;

        let context = AsyncContext::full(&runtime).await.map_err(map_js_err)?;
        let entry_path = entry
            .canonicalize()
            .unwrap_or_else(|_| entry.to_path_buf())
            .to_string_lossy()
            .to_string();

        let json_str: String = context
            .async_with(async |ctx| {
                let entry_lit = serde_json::to_string(&entry_path).unwrap();
                let bootstrap = format!(
                    r#"
                    (async () => {{
                        const mod = await import({entry_lit});
                        const def = mod.default;
                        if (!def || typeof def !== "object") {{
                            throw new Error("task module must export default defineTask({{ ... }})");
                        }}
                        return JSON.stringify({{
                            id: def.id ?? "",
                            name: def.name ?? def.id ?? "Unnamed Task",
                            description: def.description ?? null,
                            config_schema: def.config ?? {{}}
                        }});
                    }})()
                    "#
                );

                let promise: Promise = ctx
                    .eval(bootstrap)
                    .catch(&ctx)
                    .map_err(format_caught_err)?;
                let out: String = promise
                    .into_future()
                    .await
                    .catch(&ctx)
                    .map_err(format_caught_err)?;
                Ok::<String, ScriptError>(out)
            })
            .await
            .map_err(|e| ScriptError::Runtime(e.to_string()))??;

        let meta: TaskMetadata =
            serde_json::from_str(&json_str).map_err(|e| ScriptError::Runtime(e.to_string()))?;
        Ok(meta)
    }

    async fn run_task(
        &self,
        pack_root: &Path,
        entry: &Path,
        config: Value,
        host: Arc<dyn ScriptHost>,
        cancel: CancellationToken,
    ) -> Result<()> {
        let runtime = AsyncRuntime::new().map_err(map_js_err)?;
        let cancel_flag = cancel.clone();
        runtime
            .set_interrupt_handler(Some(Box::new(move || cancel_flag.is_cancelled())))
            .await;

        runtime
            .set_loader(
                PackResolver {
                    pack_root: pack_root.to_path_buf(),
                },
                PackLoader,
            )
            .await;

        let context = AsyncContext::full(&runtime).await.map_err(map_js_err)?;
        let entry_path = entry
            .canonicalize()
            .unwrap_or_else(|_| entry.to_path_buf())
            .to_string_lossy()
            .to_string();
        let config_json =
            serde_json::to_string(&config).map_err(|e| ScriptError::Runtime(e.to_string()))?;

        let exec_res: Result<()> = context
            .async_with(async |ctx| {
                install_host_bridge(&ctx, Arc::clone(&host), cancel.clone())
                    .catch(&ctx)
                    .map_err(format_caught_err)?;

                let entry_lit = serde_json::to_string(&entry_path).unwrap();
                let config_lit = serde_json::to_string(&config_json).unwrap();

                let runner = format!(
                    r#"
                    (async () => {{
                        const mod = await import({entry_lit});
                        const def = mod.default;
                        if (!def || typeof def.run !== "function") {{
                            throw new Error("task module must export default object with run(ctx)");
                        }}
                        const b = globalThis.__yep_bridge;
                        const taskCtx = {{
                            config: JSON.parse({config_lit}),
                            sleep: (ms) => b.sleep(Number(ms) || 0),
                            log: {{
                                debug: (msg, data) => b.log("debug", String(msg), data === undefined ? "" : JSON.stringify(data)),
                                info:  (msg, data) => b.log("info",  String(msg), data === undefined ? "" : JSON.stringify(data)),
                                warn:  (msg, data) => b.log("warn",  String(msg), data === undefined ? "" : JSON.stringify(data)),
                                error: (msg, data) => b.log("error", String(msg), data === undefined ? "" : JSON.stringify(data)),
                            }},
                            capture: {{
                                frame: async (saveAs) => JSON.parse(await b.capture(saveAs ? String(saveAs) : "")),
                            }},
                            vision: {{
                                findAll: async (name, opts) => {{
                                    const raw = await b.findFeatures(String(name), opts ? JSON.stringify(opts) : "{{}}");
                                    return JSON.parse(raw).map((m) => ({{
                                        name: m.name,
                                        score: m.score,
                                        x: m.rect.x,
                                        y: m.rect.y,
                                        width: m.rect.width,
                                        height: m.rect.height,
                                    }}));
                                }},
                                findFeature: async (name, opts) => {{
                                    const hits = await taskCtx.vision.findAll(name, opts);
                                    return hits.length > 0 ? hits[0] : null;
                                }},
                                waitFeature: async (name, opts) => {{
                                    const timeoutMs = Number(opts?.timeoutMs ?? 10000);
                                    const pollMs = Number(opts?.pollIntervalMs ?? 200);
                                    const deadline = Date.now() + timeoutMs;
                                    while (true) {{
                                        const hit = await taskCtx.vision.findFeature(name, opts);
                                        if (hit) return hit;
                                        if (Date.now() >= deadline) {{
                                            throw new Error(`waitFeature('${{name}}') timed out after ${{timeoutMs}}ms`);
                                        }}
                                        await taskCtx.sleep(pollMs);
                                    }}
                                }},
                                colorRatio: (region, range) =>
                                    b.colorRatio(JSON.stringify(region), JSON.stringify(range)),
                                findColorBounds: async (range, region) => {{
                                    const raw = await b.findColorBounds(
                                        JSON.stringify(range),
                                        region ? JSON.stringify(region) : ""
                                    );
                                    return raw ? JSON.parse(raw) : null;
                                }},
                                sampleGrid: async (gridBox, rows, cols, probes) => {{
                                    const raw = await b.sampleGrid(
                                        JSON.stringify(gridBox),
                                        Number(rows),
                                        Number(cols),
                                        JSON.stringify(probes)
                                    );
                                    return JSON.parse(raw);
                                }},
                            }},
                            ocr: {{
                                read: async (region) => {{
                                    const raw = await b.ocrRead(region ? JSON.stringify(region) : "");
                                    return JSON.parse(raw);
                                }},
                            }},
                            input: {{
                                click: (x, y, button) => b.click(Number(x), Number(y), button ? String(button) : "left"),
                                clickBox: (box, button) => {{
                                    const cx = Number(box.x) + Number(box.width) * 0.5;
                                    const cy = Number(box.y) + Number(box.height) * 0.5;
                                    return b.click(cx, cy, button ? String(button) : "left");
                                }},
                                moveTo: (x, y) => b.moveTo(Number(x), Number(y)),
                                drag: (fx, fy, tx, ty, durationMs) =>
                                    b.drag(Number(fx), Number(fy), Number(tx), Number(ty), Number(durationMs ?? 200)),
                                keyTap: (key, holdMs) => b.keyTap(String(key), Number(holdMs ?? 50)),
                                scroll: (x, y, deltaY) => b.scroll(Number(x), Number(y), Number(deltaY)),
                            }},
                            debug: {{
                                drawBox: (box, opts) => b.drawBox(
                                    Number(box.x),
                                    Number(box.y),
                                    Number(box.width),
                                    Number(box.height),
                                    opts?.label ? String(opts.label) : "",
                                    opts?.color ? String(opts.color) : ""
                                ),
                            }},
                            notify: {{
                                send: (msg) => b.notify(String(msg)),
                            }},
                        }};
                        await def.run(taskCtx);
                    }})()
                    "#
                );

                let promise: Promise = ctx
                    .eval(runner)
                    .catch(&ctx)
                    .map_err(format_caught_err)?;
                let _: () = promise
                    .into_future()
                    .await
                    .catch(&ctx)
                    .map_err(format_caught_err)?;
                Ok(())
            })
            .await
            .map_err(|e| ScriptError::Runtime(e.to_string()))
            .and_then(|inner| inner);

        if cancel.is_cancelled() {
            return Err(ScriptError::Cancelled);
        }
        exec_res
    }
}

fn install_host_bridge<'js>(
    ctx: &Ctx<'js>,
    host: Arc<dyn ScriptHost>,
    cancel: CancellationToken,
) -> rquickjs::Result<()> {
    let bridge = Object::new(ctx.clone())?;

    // log(level, message, data_json)
    {
        let host = Arc::clone(&host);
        bridge.set(
            "log",
            Function::new(ctx.clone(), move |level: String, msg: String, data_json: String| {
                let data = if data_json.is_empty() {
                    None
                } else {
                    serde_json::from_str::<Value>(&data_json).ok()
                };
                host.log(&level, &msg, data);
            })?,
        )?;
    }

    // drawBox(x, y, w, h, label, color)
    {
        let host = Arc::clone(&host);
        bridge.set(
            "drawBox",
            Function::new(
                ctx.clone(),
                move |x: f64, y: f64, w: f64, h: f64, label: String, color: String| {
                    host.draw_debug_box(
                        BoxRect::normalized(x as f32, y as f32, w as f32, h as f32),
                        if label.is_empty() { None } else { Some(label) },
                        if color.is_empty() { None } else { Some(color) },
                    );
                },
            )?,
        )?;
    }

    // sleep(ms)
    {
        let cancel = cancel.clone();
        bridge.set(
            "sleep",
            Function::new(
                ctx.clone(),
                Async(move |ms: u64| {
                    let cancel = cancel.clone();
                    async move {
                        tokio::select! {
                            _ = tokio::time::sleep(Duration::from_millis(ms)) => Ok::<(), JsError>(()),
                            _ = cancel.cancelled() => Err(JsError::Unknown),
                        }
                    }
                }),
            )?,
        )?;
    }

    // capture(saveAs) -> JSON string
    {
        let host = Arc::clone(&host);
        bridge.set(
            "capture",
            Function::new(
                ctx.clone(),
                Async(move |save_as: String| {
                    let host = Arc::clone(&host);
                    async move {
                        let frame = host
                            .capture_frame()
                            .await
                            .map_err(|_| JsError::Unknown)?;
                        let saved_path = if !save_as.is_empty() {
                            Some(
                                host.save_screenshot(&save_as, &frame)
                                    .map_err(|_| JsError::Unknown)?,
                            )
                        } else {
                            None
                        };
                        let info = json!({
                            "width": frame.width,
                            "height": frame.height,
                            "timestampMs": frame.timestamp_ms,
                            "savedPath": saved_path
                        });
                        Ok::<String, JsError>(info.to_string())
                    }
                }),
            )?,
        )?;
    }

    // click(x, y, button)
    {
        let host = Arc::clone(&host);
        bridge.set(
            "click",
            Function::new(
                ctx.clone(),
                Async(move |x: f64, y: f64, button: String| {
                    let host = Arc::clone(&host);
                    async move {
                        let btn = match button.as_str() {
                            "right" => MouseButton::Right,
                            "middle" => MouseButton::Middle,
                            _ => MouseButton::Left,
                        };
                        host.click(x as f32, y as f32, btn)
                            .await
                            .map_err(|_| JsError::Unknown)
                    }
                }),
            )?,
        )?;
    }

    // moveTo(x, y)
    {
        let host = Arc::clone(&host);
        bridge.set(
            "moveTo",
            Function::new(
                ctx.clone(),
                Async(move |x: f64, y: f64| {
                    let host = Arc::clone(&host);
                    async move {
                        host.move_to(x as f32, y as f32)
                            .await
                            .map_err(|_| JsError::Unknown)
                    }
                }),
            )?,
        )?;
    }

    // drag(fx, fy, tx, ty, durationMs)
    {
        let host = Arc::clone(&host);
        bridge.set(
            "drag",
            Function::new(
                ctx.clone(),
                Async(move |fx: f64, fy: f64, tx: f64, ty: f64, duration_ms: u64| {
                    let host = Arc::clone(&host);
                    async move {
                        host.drag((fx as f32, fy as f32), (tx as f32, ty as f32), duration_ms)
                            .await
                            .map_err(|_| JsError::Unknown)
                    }
                }),
            )?,
        )?;
    }

    // keyTap(key, holdMs)
    {
        let host = Arc::clone(&host);
        bridge.set(
            "keyTap",
            Function::new(
                ctx.clone(),
                Async(move |key: String, hold_ms: u64| {
                    let host = Arc::clone(&host);
                    async move {
                        host.key_tap(KeyCode::new(key), hold_ms)
                            .await
                            .map_err(|_| JsError::Unknown)
                    }
                }),
            )?,
        )?;
    }

    // scroll(x, y, deltaY)
    {
        let host = Arc::clone(&host);
        bridge.set(
            "scroll",
            Function::new(
                ctx.clone(),
                Async(move |x: f64, y: f64, delta_y: f64| {
                    let host = Arc::clone(&host);
                    async move {
                        host.scroll(x as f32, y as f32, delta_y as f32)
                            .await
                            .map_err(|_| JsError::Unknown)
                    }
                }),
            )?,
        )?;
    }

    // notify(message)
    {
        let host = Arc::clone(&host);
        bridge.set(
            "notify",
            Function::new(
                ctx.clone(),
                Async(move |msg: String| {
                    let host = Arc::clone(&host);
                    async move { host.notify(&msg).await.map_err(|_| JsError::Unknown) }
                }),
            )?,
        )?;
    }

    // findFeatures(name, optsJson) -> JSON array of MatchResult
    {
        let host = Arc::clone(&host);
        bridge.set(
            "findFeatures",
            Function::new(
                ctx.clone(),
                Async(move |name: String, opts_json: String| {
                    let host = Arc::clone(&host);
                    async move {
                        let opts = parse_match_options(&opts_json);
                        let hits = host
                            .find_features(&name, opts)
                            .await
                            .map_err(|_| JsError::Unknown)?;
                        serde_json::to_string(&hits).map_err(|_| JsError::Unknown)
                    }
                }),
            )?,
        )?;
    }

    // colorRatio(regionJson, rangeJson) -> f64
    {
        let host = Arc::clone(&host);
        bridge.set(
            "colorRatio",
            Function::new(
                ctx.clone(),
                Async(move |region_json: String, range_json: String| {
                    let host = Arc::clone(&host);
                    async move {
                        let region: BoxRect =
                            serde_json::from_str(&region_json).map_err(|_| JsError::Unknown)?;
                        let range = parse_color_range(&range_json).ok_or(JsError::Unknown)?;
                        let ratio = host
                            .color_ratio(region, range)
                            .await
                            .map_err(|_| JsError::Unknown)?;
                        Ok::<f64, JsError>(ratio as f64)
                    }
                }),
            )?,
        )?;
    }

    // findColorBounds(rangeJson, regionJson) -> JSON BoxRect or ""
    {
        let host = Arc::clone(&host);
        bridge.set(
            "findColorBounds",
            Function::new(
                ctx.clone(),
                Async(move |range_json: String, region_json: String| {
                    let host = Arc::clone(&host);
                    async move {
                        let range = parse_color_range(&range_json).ok_or(JsError::Unknown)?;
                        let region = if region_json.is_empty() {
                            None
                        } else {
                            Some(
                                serde_json::from_str::<BoxRect>(&region_json)
                                    .map_err(|_| JsError::Unknown)?,
                            )
                        };
                        let bounds = host
                            .find_color_bounds(range, region)
                            .await
                            .map_err(|_| JsError::Unknown)?;
                        match bounds {
                            Some(b) => serde_json::to_string(&b).map_err(|_| JsError::Unknown),
                            None => Ok(String::new()),
                        }
                    }
                }),
            )?,
        )?;
    }

    // sampleGrid(gridBoxJson, rows, cols, probesJson) -> JSON array
    {
        let host = Arc::clone(&host);
        bridge.set(
            "sampleGrid",
            Function::new(
                ctx.clone(),
                Async(
                    move |grid_json: String, rows: usize, cols: usize, probes_json: String| {
                        let host = Arc::clone(&host);
                        async move {
                            let grid_box: BoxRect =
                                serde_json::from_str(&grid_json).map_err(|_| JsError::Unknown)?;
                            let probes =
                                parse_color_probes(&probes_json).ok_or(JsError::Unknown)?;
                            let res = host
                                .sample_grid(grid_box, rows, cols, probes)
                                .await
                                .map_err(|_| JsError::Unknown)?;
                            serde_json::to_string(&res).map_err(|_| JsError::Unknown)
                        }
                    },
                ),
            )?,
        )?;
    }

    // ocrRead(regionJson) -> JSON array of OcrBox
    {
        let host = Arc::clone(&host);
        bridge.set(
            "ocrRead",
            Function::new(
                ctx.clone(),
                Async(move |region_json: String| {
                    let host = Arc::clone(&host);
                    async move {
                        let region = if region_json.is_empty() {
                            None
                        } else {
                            Some(
                                serde_json::from_str::<BoxRect>(&region_json)
                                    .map_err(|_| JsError::Unknown)?,
                            )
                        };
                        let boxes = host
                            .ocr_read(region)
                            .await
                            .map_err(|_| JsError::Unknown)?;
                        serde_json::to_string(&boxes).map_err(|_| JsError::Unknown)
                    }
                }),
            )?,
        )?;
    }

    ctx.globals().set("__yep_bridge", bridge)?;
    Ok(())
}

fn parse_match_options(json_str: &str) -> MatchOptions {
    let mut opts = MatchOptions::default();
    if let Ok(val) = serde_json::from_str::<Value>(json_str) {
        if let Some(t) = val.get("threshold").and_then(|v| v.as_f64()) {
            opts.threshold = t as f32;
        }
        if let Some(m) = val.get("maxResults").and_then(|v| v.as_u64()) {
            opts.max_results = m as usize;
        }
        if let Some(r) = val.get("region") {
            if let Ok(rect) = serde_json::from_value::<BoxRect>(r.clone()) {
                opts.region = Some(rect);
            }
        }
    }
    opts
}

fn parse_color_range_val(val: &Value) -> Option<ColorRange> {
    let pair = |key: &str| -> Option<(u8, u8)> {
        let arr = val.get(key)?.as_array()?;
        let lo = arr.first()?.as_u64()? as u8;
        let hi = arr.get(1)?.as_u64()? as u8;
        Some((lo, hi))
    };
    Some(ColorRange::rgb(pair("r")?, pair("g")?, pair("b")?))
}

fn parse_color_range(json_str: &str) -> Option<ColorRange> {
    let val = serde_json::from_str::<Value>(json_str).ok()?;
    parse_color_range_val(&val)
}

fn parse_color_probes(json_str: &str) -> Option<Vec<ColorProbe>> {
    let arr = serde_json::from_str::<Value>(json_str).ok()?.as_array()?.clone();
    let mut out = Vec::with_capacity(arr.len());
    for item in arr {
        let name = item.get("name")?.as_str()?.to_string();
        let range = parse_color_range_val(item.get("range")?)?;
        let sub_rect = match item.get("subRect").and_then(|v| v.as_array()) {
            Some(sr) if sr.len() == 4 => [
                sr[0].as_f64()? as f32,
                sr[1].as_f64()? as f32,
                sr[2].as_f64()? as f32,
                sr[3].as_f64()? as f32,
            ],
            _ => [0.0, 0.0, 1.0, 1.0],
        };
        out.push(ColorProbe {
            name,
            range,
            sub_rect,
        });
    }
    Some(out)
}

fn map_js_err(e: JsError) -> ScriptError {
    ScriptError::Runtime(e.to_string())
}

fn format_caught_err(e: CaughtError<'_>) -> ScriptError {
    match e {
        CaughtError::Error(err) => ScriptError::Runtime(err.to_string()),
        CaughtError::Exception(exc) => {
            let msg = exc.message().unwrap_or_else(|| "JS exception".to_string());
            let stack = exc.stack().unwrap_or_default();
            if stack.is_empty() {
                ScriptError::Runtime(msg)
            } else {
                ScriptError::Runtime(format!("{msg}\n{stack}"))
            }
        }
        CaughtError::Value(val) => ScriptError::Runtime(format!("JS thrown value: {val:?}")),
    }
}
