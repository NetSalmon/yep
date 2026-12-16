use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use tokio_util::sync::CancellationToken;
use tracing::{info, warn};
use yep_device::DeviceBackend;

use crate::{GamePack, Result, TaskExecutor, TaskKind};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TriggerSummary {
    pub pack_id: String,
    pub task_id: String,
    pub ticks: u64,
    pub failures: u64,
}

/// Runs a `TaskKind::Trigger` task on a fixed polling interval until cancelled.
pub struct TriggerRunner<'a> {
    executor: &'a TaskExecutor,
}

impl<'a> TriggerRunner<'a> {
    pub fn new(executor: &'a TaskExecutor) -> Self {
        Self { executor }
    }

    pub async fn run_loop(
        &self,
        pack: &GamePack,
        task_id: &str,
        device: Arc<dyn DeviceBackend>,
        cancel: CancellationToken,
    ) -> Result<TriggerSummary> {
        let (decl, _) = pack.find_task(task_id)?;
        let interval_ms = decl.interval_ms.unwrap_or(500).max(20);
        if decl.kind != TaskKind::Trigger {
            warn!(
                pack = %pack.manifest.pack.id,
                task = %task_id,
                "running non-trigger task inside TriggerRunner loop"
            );
        }

        info!(
            pack = %pack.manifest.pack.id,
            task = %task_id,
            interval_ms,
            "starting trigger loop"
        );

        let mut ticks = 0u64;
        let mut failures = 0u64;

        while !cancel.is_cancelled() {
            ticks += 1;
            let outcome = self
                .executor
                .run_one_time(pack, task_id, Arc::clone(&device), cancel.clone())
                .await?;
            if outcome.status == "cancelled" {
                break;
            }
            if outcome.status != "succeeded" {
                failures += 1;
                warn!(
                    task = %task_id,
                    tick = ticks,
                    error = ?outcome.error,
                    "trigger tick failed; continuing loop"
                );
            }

            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(interval_ms)) => {}
                _ = cancel.cancelled() => break,
            }
        }

        Ok(TriggerSummary {
            pack_id: pack.manifest.pack.id.clone(),
            task_id: task_id.to_string(),
            ticks,
            failures,
        })
    }
}
