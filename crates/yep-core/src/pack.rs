use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use yep_device::BrowserCdpMode;

use crate::{CoreError, Result};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackManifest {
    pub pack: PackMeta,
    #[serde(default)]
    pub target: TargetConfig,
    #[serde(default)]
    pub permissions: PackPermissions,
    #[serde(default)]
    pub tasks: Vec<TaskDecl>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct PackMeta {
    pub id: String,
    pub name: String,
    pub version: String,
    #[serde(default)]
    pub description: Option<String>,
    #[serde(default)]
    pub min_yep_version: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TargetConfig {
    #[serde(default = "default_preferred_targets")]
    pub preferred: Vec<String>,
    #[serde(default = "default_reference_resolution")]
    pub reference_resolution: [u32; 2],
    #[serde(default)]
    pub browser_cdp: Option<BrowserTargetConfig>,
    #[serde(default)]
    pub windows_window: Option<WindowsTargetConfig>,
}

impl Default for TargetConfig {
    fn default() -> Self {
        Self {
            preferred: default_preferred_targets(),
            reference_resolution: default_reference_resolution(),
            browser_cdp: None,
            windows_window: None,
        }
    }
}

fn default_preferred_targets() -> Vec<String> {
    vec!["browser_cdp".to_string()]
}

fn default_reference_resolution() -> [u32; 2] {
    [1280, 720]
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct BrowserTargetConfig {
    pub initial_url: Option<String>,
    pub url_pattern: Option<String>,
    /// Optional attach endpoint (reserved for future milestone).
    #[serde(default)]
    pub attach_endpoint: Option<String>,
}

impl BrowserTargetConfig {
    pub fn cdp_mode(&self) -> BrowserCdpMode {
        match &self.attach_endpoint {
            Some(ep) if !ep.is_empty() => BrowserCdpMode::Attach {
                endpoint: ep.clone(),
            },
            _ => BrowserCdpMode::Launch,
        }
    }
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WindowsTargetConfig {
    #[serde(default)]
    pub process_names: Vec<String>,
    pub title_regex: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct PackPermissions {
    #[serde(default)]
    pub allow_network: bool,
    #[serde(default = "default_true")]
    pub allow_notify: bool,
    #[serde(default)]
    pub allow_shell: bool,
}

fn default_true() -> bool {
    true
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TaskKind {
    OneTime,
    Trigger,
}

impl Default for TaskKind {
    fn default() -> Self {
        Self::OneTime
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TaskDecl {
    pub id: String,
    pub entry: PathBuf,
    #[serde(default)]
    pub kind: TaskKind,
    #[serde(default)]
    pub interval_ms: Option<u64>,
}

/// A loaded and validated Game Pack rooted on disk.
#[derive(Debug, Clone)]
pub struct GamePack {
    pub root: PathBuf,
    pub manifest: PackManifest,
}

impl GamePack {
    pub fn load(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref().to_path_buf();
        let manifest_path = root.join("pack.toml");
        if !manifest_path.is_file() {
            return Err(CoreError::InvalidPack {
                path: root.display().to_string(),
                reason: "missing pack.toml".to_string(),
            });
        }

        let raw = std::fs::read_to_string(&manifest_path)?;
        let manifest: PackManifest = toml::from_str(&raw)?;

        if manifest.pack.id.trim().is_empty() {
            return Err(CoreError::InvalidPack {
                path: root.display().to_string(),
                reason: "pack.id must not be empty".to_string(),
            });
        }

        for task in &manifest.tasks {
            let entry_path = root.join(&task.entry);
            if !entry_path.is_file() {
                return Err(CoreError::InvalidPack {
                    path: root.display().to_string(),
                    reason: format!(
                        "task '{}' entry '{}' does not exist",
                        task.id,
                        task.entry.display()
                    ),
                });
            }
        }

        Ok(Self { root, manifest })
    }

    pub fn discover_in(packs_dir: impl AsRef<Path>) -> Result<Vec<Self>> {
        let dir = packs_dir.as_ref();
        if !dir.is_dir() {
            return Ok(Vec::new());
        }
        let mut packs = Vec::new();
        for entry in std::fs::read_dir(dir)? {
            let entry = entry?;
            let p = entry.path();
            if p.is_dir() && p.join("pack.toml").is_file() {
                packs.push(Self::load(&p)?);
            }
        }
        packs.sort_by(|a, b| a.manifest.pack.id.cmp(&b.manifest.pack.id));
        Ok(packs)
    }

    pub fn find_task(&self, task_id: &str) -> Result<(&TaskDecl, PathBuf)> {
        let decl = self
            .manifest
            .tasks
            .iter()
            .find(|t| t.id == task_id)
            .ok_or_else(|| CoreError::TaskNotFound(task_id.to_string()))?;
        Ok((decl, self.root.join(&decl.entry)))
    }
}
