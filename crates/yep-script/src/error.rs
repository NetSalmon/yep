use thiserror::Error;

pub type Result<T> = std::result::Result<T, ScriptError>;

#[derive(Debug, Error)]
pub enum ScriptError {
    #[error("typescript transpile error in {path}: {message}")]
    Transpile { path: String, message: String },

    #[error("module resolution error: {0}")]
    ModuleResolve(String),

    #[error("javascript runtime error: {0}")]
    Runtime(String),

    #[error("task cancelled")]
    Cancelled,

    #[error("host api error: {0}")]
    Host(String),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}
