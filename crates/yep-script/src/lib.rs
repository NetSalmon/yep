pub mod error;
pub mod host;
pub mod quickjs;
pub mod transpile;

use std::path::Path;
use std::sync::Arc;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;

pub use error::{Result, ScriptError};
pub use host::ScriptHost;
pub use quickjs::QuickJsEngine;
pub use transpile::transpile_ts;

/// Embedded TypeScript declarations for user scripts and MCP `get_api_types`.
pub const YEP_SDK_DTS: &str = include_str!("../../../sdk/yep.d.ts");

/// Metadata extracted from a task script's `export default defineTask({ ... })`.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskMetadata {
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub config_schema: serde_json::Value,
}

/// Engine-agnostic trait for executing Game Pack scripts (QuickJS default, V8/etc. extensible).
#[async_trait]
pub trait ScriptEngine: Send + Sync {
    fn id(&self) -> &'static str;

    /// Load and inspect a task module without executing `run()`.
    async fn inspect_task(&self, pack_root: &Path, entry: &Path) -> Result<TaskMetadata>;

    /// Execute a task module's `run(ctx)` with cooperative cancellation.
    async fn run_task(
        &self,
        pack_root: &Path,
        entry: &Path,
        config: serde_json::Value,
        host: Arc<dyn ScriptHost>,
        cancel: CancellationToken,
    ) -> Result<()>;
}
