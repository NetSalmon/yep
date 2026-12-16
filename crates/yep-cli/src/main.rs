use std::path::PathBuf;
use std::sync::Arc;

use anyhow::{bail, Result};
use clap::{Parser, Subcommand, ValueEnum};
use tokio_util::sync::CancellationToken;
use tracing_subscriber::EnvFilter;
use yep_core::{ConfigStore, EventBus, GamePack, TaskExecutor, TaskKind, TriggerRunner};
use yep_device::{
    BrowserCdpConfig, BrowserCdpDevice, BrowserCdpMode, DeviceBackend, MockDevice,
    WindowsWindowConfig, WindowsWindowDevice,
};
use yep_mcp::{serve_mcp, McpServerConfig};
use yep_script::{QuickJsEngine, ScriptEngine, YEP_SDK_DTS};

#[derive(Debug, Parser)]
#[command(name = "yep", version, about = "Unified Rust automation runtime for Game Packs")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
}

#[derive(Debug, Subcommand)]
enum Commands {
    /// Manage and inspect Game Packs
    Pack {
        #[command(subcommand)]
        action: PackAction,
    },
    /// Run a task from a Game Pack
    Run {
        /// Path to the Game Pack directory
        pack: PathBuf,
        /// Task ID declared in pack.toml
        task: String,
        /// Device backend to use
        #[arg(long, value_enum, default_value = "cdp")]
        backend: BackendArg,
        /// Override initial URL for browser CDP backend
        #[arg(long)]
        url: Option<String>,
        /// Reserved option: attach to an existing CDP debugging endpoint (not implemented yet)
        #[arg(long)]
        attach_endpoint: Option<String>,
        /// Run browser in headless mode
        #[arg(long, default_value_t = false)]
        headless: bool,
    },
    /// Start the local MCP server for AI-assisted Vibe Coding
    Mcp {
        /// Path to the Game Pack directory
        #[arg(long)]
        pack: PathBuf,
        /// Device backend to use
        #[arg(long, value_enum, default_value = "cdp")]
        backend: BackendArg,
        /// Port on 127.0.0.1 (0 picks an ephemeral port)
        #[arg(long, default_value_t = 0)]
        port: u16,
        /// Override initial URL for browser CDP backend
        #[arg(long)]
        url: Option<String>,
        /// Reserved option: attach to an existing CDP debugging endpoint (not implemented yet)
        #[arg(long)]
        attach_endpoint: Option<String>,
        /// Run browser in headless mode
        #[arg(long, default_value_t = false)]
        headless: bool,
    },
    /// Export yep.d.ts TypeScript declarations for IDE & AI agents
    Types {
        /// Destination file path (defaults to stdout)
        #[arg(long)]
        out: Option<PathBuf>,
    },
}

#[derive(Debug, Subcommand)]
enum PackAction {
    /// List Game Packs under a directory
    List {
        #[arg(default_value = "packs")]
        dir: PathBuf,
    },
    /// Inspect a Game Pack and its task schemas
    Inspect { pack: PathBuf },
    /// Scaffold a new Game Pack directory
    Init {
        /// Pack ID (e.g. my-cloud-game)
        id: String,
        /// Parent directory where the pack folder will be created
        #[arg(long, default_value = "packs")]
        dir: PathBuf,
    },
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum BackendArg {
    Cdp,
    Windows,
    Mock,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            EnvFilter::try_from_default_env().unwrap_or_else(|_| EnvFilter::new("info")),
        )
        .init();

    let cli = Cli::parse();
    let engine = Arc::new(QuickJsEngine::new());

    match cli.command {
        Commands::Mcp {
            pack,
            backend,
            port,
            url,
            attach_endpoint,
            headless,
        } => {
            let loaded = GamePack::load(&pack)?;
            let [ref_w, ref_h] = loaded.manifest.target.reference_resolution;

            let device: Arc<dyn DeviceBackend> = match backend {
                BackendArg::Mock => Arc::new(MockDevice::new(ref_w, ref_h)),
                BackendArg::Windows => {
                    let win_target = loaded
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
                    Arc::new(WindowsWindowDevice::connect(cfg)?)
                }
                BackendArg::Cdp => {
                    let cdp_target = loaded.manifest.target.browser_cdp.clone().unwrap_or_default();
                    let mode = match attach_endpoint {
                        Some(ep) => BrowserCdpMode::Attach { endpoint: ep },
                        None => cdp_target.cdp_mode(),
                    };
                    let cfg = BrowserCdpConfig {
                        mode,
                        initial_url: url.or(cdp_target.initial_url),
                        viewport: (ref_w, ref_h),
                        headless,
                        profile_dir: Some(PathBuf::from("profiles").join(&loaded.manifest.pack.id)),
                        ..Default::default()
                    };
                    Arc::new(BrowserCdpDevice::connect(cfg).await?)
                }
            };

            let shutdown = CancellationToken::new();
            let shutdown_ctrlc = shutdown.clone();
            tokio::spawn(async move {
                if tokio::signal::ctrl_c().await.is_ok() {
                    tracing::info!("Ctrl+C received, shutting down MCP server...");
                    shutdown_ctrlc.cancel();
                }
            });

            let mcp_cfg = McpServerConfig {
                pack_dir: pack,
                logs_root: PathBuf::from("logs"),
                configs_root: PathBuf::from("configs"),
                port,
                token: None,
            };
            serve_mcp(mcp_cfg, engine, device, None, EventBus::default(), shutdown).await?;
        }
        Commands::Types { out } => {
            if let Some(path) = out {
                if let Some(parent) = path.parent() {
                    if !parent.as_os_str().is_empty() {
                        std::fs::create_dir_all(parent)?;
                    }
                }
                std::fs::write(&path, YEP_SDK_DTS)?;
                println!("Wrote TypeScript declarations to {}", path.display());
            } else {
                print!("{YEP_SDK_DTS}");
            }
        }
        Commands::Pack { action } => match action {
            PackAction::List { dir } => {
                let packs = GamePack::discover_in(&dir)?;
                if packs.is_empty() {
                    println!("No Game Packs found in {}", dir.display());
                } else {
                    for pack in packs {
                        println!(
                            "{} ({}) v{} — {} task(s) [{}]",
                            pack.manifest.pack.id,
                            pack.manifest.pack.name,
                            pack.manifest.pack.version,
                            pack.manifest.tasks.len(),
                            pack.root.display()
                        );
                    }
                }
            }
            PackAction::Inspect { pack } => {
                let loaded = GamePack::load(&pack)?;
                println!(
                    "Pack: {} ({}) v{}",
                    loaded.manifest.pack.id,
                    loaded.manifest.pack.name,
                    loaded.manifest.pack.version
                );
                println!(
                    "Reference resolution: {}x{}",
                    loaded.manifest.target.reference_resolution[0],
                    loaded.manifest.target.reference_resolution[1]
                );
                for decl in &loaded.manifest.tasks {
                    let entry = loaded.root.join(&decl.entry);
                    let meta = engine.inspect_task(&loaded.root, &entry).await?;
                    println!(
                        "  - {} ({:?}): {} — {}",
                        decl.id,
                        decl.kind,
                        meta.name,
                        meta.description.unwrap_or_default()
                    );
                    if meta.config_schema.as_object().is_some_and(|m| !m.is_empty()) {
                        println!(
                            "    config schema: {}",
                            serde_json::to_string(&meta.config_schema)?
                        );
                    }
                }
            }
            PackAction::Init { id, dir } => {
                init_pack(&dir, &id)?;
            }
        },
        Commands::Run {
            pack,
            task,
            backend,
            url,
            attach_endpoint,
            headless,
        } => {
            let loaded = GamePack::load(&pack)?;
            let [ref_w, ref_h] = loaded.manifest.target.reference_resolution;

            let device: Arc<dyn DeviceBackend> = match backend {
                BackendArg::Mock => Arc::new(MockDevice::new(ref_w, ref_h)),
                BackendArg::Windows => {
                    let win_target = loaded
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
                    Arc::new(WindowsWindowDevice::connect(cfg)?)
                }
                BackendArg::Cdp => {
                    let cdp_target = loaded.manifest.target.browser_cdp.clone().unwrap_or_default();
                    let mode = match attach_endpoint {
                        Some(ep) => BrowserCdpMode::Attach { endpoint: ep },
                        None => cdp_target.cdp_mode(),
                    };
                    let cfg = BrowserCdpConfig {
                        mode,
                        initial_url: url.or(cdp_target.initial_url),
                        viewport: (ref_w, ref_h),
                        headless,
                        profile_dir: Some(PathBuf::from("profiles").join(&loaded.manifest.pack.id)),
                        ..Default::default()
                    };
                    Arc::new(BrowserCdpDevice::connect(cfg).await?)
                }
            };

            let executor = TaskExecutor::new(
                engine,
                ConfigStore::new("configs"),
                EventBus::default(),
                "logs",
            );

            let cancel = CancellationToken::new();
            let cancel_ctrlc = cancel.clone();
            tokio::spawn(async move {
                if tokio::signal::ctrl_c().await.is_ok() {
                    tracing::warn!("Ctrl+C received, cancelling running task...");
                    cancel_ctrlc.cancel();
                }
            });

            let (decl, _) = loaded.find_task(&task)?;
            if decl.kind == TaskKind::Trigger {
                let runner = TriggerRunner::new(&executor);
                let summary = runner.run_loop(&loaded, &task, device, cancel).await?;
                println!("{}", serde_json::to_string_pretty(&summary)?);
            } else {
                let outcome = executor
                    .run_one_time(&loaded, &task, device, cancel)
                    .await?;
                println!("{}", serde_json::to_string_pretty(&outcome)?);
                if outcome.status != "succeeded" {
                    bail!(
                        "task '{}' ended with status '{}': {}",
                        task,
                        outcome.status,
                        outcome.error.unwrap_or_default()
                    );
                }
            }
        }
    }

    Ok(())
}

fn init_pack(parent: &PathBuf, id: &str) -> Result<()> {
    let root = parent.join(id);
    if root.exists() {
        bail!("directory already exists: {}", root.display());
    }
    std::fs::create_dir_all(root.join("scripts/tasks"))?;
    std::fs::create_dir_all(root.join("assets/images"))?;

    let manifest = format!(
        r#"[pack]
id = "{id}"
name = "{id}"
version = "0.1.0"
min_yep_version = "0.1.0"

[target]
preferred = ["browser_cdp"]
reference_resolution = [1280, 720]

[target.browser_cdp]
initial_url = "https://example.com"
# attach_endpoint = "http://127.0.0.1:9222" # 预留：连接已有调试端口

[permissions]
allow_network = false
allow_notify = true
allow_shell = false

[[tasks]]
id = "hello"
entry = "scripts/tasks/hello.ts"
kind = "one_time"
"#
    );
    std::fs::write(root.join("pack.toml"), manifest)?;
    std::fs::write(root.join("yep.d.ts"), YEP_SDK_DTS)?;

    let task_ts = r##"import { defineTask, Box } from "yep";

export default defineTask({
  id: "hello",
  name: "Hello Yep",
  description: "Capture a screenshot and click the center of the viewport",
  config: {
    clicks: { type: "number", label: "点击次数", default: 1, min: 1, max: 5 },
  },
  async run(ctx) {
    ctx.log.info("Starting hello task", { clicks: ctx.config.clicks });
    const frame = await ctx.capture.frame("initial");
    ctx.log.info(`Captured ${frame.width}x${frame.height}`, { savedPath: frame.savedPath });

    const centerBox = Box.normalized(0.45, 0.45, 0.1, 0.1);
    ctx.debug.drawBox(centerBox, { label: "center", color: "#22c55e" });
    for (let i = 0; i < ctx.config.clicks; i++) {
      await ctx.input.clickBox(centerBox);
      await ctx.sleep(100);
    }
    await ctx.notify.send("Hello task finished!");
  },
});
"##;
    std::fs::write(root.join("scripts/tasks/hello.ts"), task_ts)?;

    println!("Initialized Game Pack at {}", root.display());
    Ok(())
}
