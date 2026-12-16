use thiserror::Error;

pub type Result<T> = std::result::Result<T, CoreError>;

#[derive(Debug, Error)]
pub enum CoreError {
    #[error("invalid game pack at {path}: {reason}")]
    InvalidPack { path: String, reason: String },

    #[error("task '{0}' not found in game pack")]
    TaskNotFound(String),

    #[error("device error: {0}")]
    Device(#[from] yep_device::DeviceError),

    #[error("script error: {0}")]
    Script(#[from] yep_script::ScriptError),

    #[error("toml parse error: {0}")]
    Toml(#[from] toml::de::Error),

    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}
