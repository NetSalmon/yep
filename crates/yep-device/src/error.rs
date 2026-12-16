use thiserror::Error;

pub type Result<T> = std::result::Result<T, DeviceError>;

#[derive(Debug, Error)]
pub enum DeviceError {
    #[error("feature not implemented: {0}")]
    NotImplemented(String),

    #[error("platform not supported: {0}")]
    PlatformNotSupported(String),

    #[error("window not found matching criteria: {0}")]
    WindowNotFound(String),

    #[error("browser executable not found; install chromium/chrome or set executable_path")]
    BrowserNotFound,

    #[error("failed to launch browser: {0}")]
    LaunchFailed(String),

    #[error("cdp protocol error: {0}")]
    Cdp(String),

    #[error("image decode/encode error: {0}")]
    Image(String),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),
}
