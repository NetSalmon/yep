use std::path::PathBuf;

use serde_json::{Map, Value};

use crate::Result;

/// Persists per-pack, per-task user configuration under `configs/<pack_id>/<task_id>.json`.
#[derive(Debug, Clone)]
pub struct ConfigStore {
    root: PathBuf,
}

impl ConfigStore {
    pub fn new(root: impl Into<PathBuf>) -> Self {
        Self { root: root.into() }
    }

    fn config_path(&self, pack_id: &str, task_id: &str) -> PathBuf {
        self.root.join(pack_id).join(format!("{task_id}.json"))
    }

    /// Load persisted config and fill missing keys from the task's declarative schema defaults.
    pub fn load_merged(&self, pack_id: &str, task_id: &str, schema: &Value) -> Result<Value> {
        let mut merged = extract_schema_defaults(schema);
        let path = self.config_path(pack_id, task_id);
        if path.is_file() {
            let raw = std::fs::read_to_string(path)?;
            let saved: Value = serde_json::from_str(&raw)?;
            if let (Value::Object(base), Value::Object(over)) = (&mut merged, saved) {
                for (k, v) in over {
                    base.insert(k, v);
                }
            }
        }
        Ok(merged)
    }

    pub fn save(&self, pack_id: &str, task_id: &str, config: &Value) -> Result<()> {
        let path = self.config_path(pack_id, task_id);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let formatted = serde_json::to_string_pretty(config)?;
        std::fs::write(path, formatted)?;
        Ok(())
    }
}

/// Extract `{ key: field.default }` from a task's declarative config schema.
pub fn extract_schema_defaults(schema: &Value) -> Value {
    let mut out = Map::new();
    if let Some(obj) = schema.as_object() {
        for (k, field) in obj {
            if let Some(default_val) = field.get("default") {
                out.insert(k.clone(), default_val.clone());
            }
        }
    }
    Value::Object(out)
}
