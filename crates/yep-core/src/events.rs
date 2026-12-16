use serde::{Deserialize, Serialize};
use serde_json::Value;
use tokio::sync::broadcast;
use yep_device::BoxRect;

/// Framework-neutral events emitted by `yep-core` and consumed by CLI, Tauri GUI, and MCP.
#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum YepEvent {
    TaskStarted {
        run_id: String,
        pack_id: String,
        task_id: String,
    },
    TaskLog {
        run_id: String,
        level: String,
        message: String,
        data: Option<Value>,
    },
    DebugBox {
        run_id: String,
        rect: BoxRect,
        label: Option<String>,
        color: Option<String>,
    },
    Notification {
        run_id: String,
        message: String,
    },
    TaskFinished {
        run_id: String,
        pack_id: String,
        task_id: String,
    },
    TaskFailed {
        run_id: String,
        pack_id: String,
        task_id: String,
        error: String,
    },
}

#[derive(Clone)]
pub struct EventBus {
    tx: broadcast::Sender<YepEvent>,
}

impl EventBus {
    pub fn new(capacity: usize) -> Self {
        let (tx, _) = broadcast::channel(capacity);
        Self { tx }
    }

    pub fn emit(&self, event: YepEvent) {
        let _ = self.tx.send(event);
    }

    pub fn subscribe(&self) -> broadcast::Receiver<YepEvent> {
        self.tx.subscribe()
    }
}

impl Default for EventBus {
    fn default() -> Self {
        Self::new(256)
    }
}
