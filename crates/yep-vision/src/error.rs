use thiserror::Error;

pub type Result<T> = std::result::Result<T, VisionError>;

#[derive(Debug, Error)]
pub enum VisionError {
    #[error("feature template '{0}' not found")]
    FeatureNotFound(String),

    #[error("invalid coco dataset: {0}")]
    InvalidCoco(String),

    #[error("image error: {0}")]
    Image(String),

    #[error("ocr engine not configured: {0}")]
    OcrUnavailable(String),

    #[error("io error: {0}")]
    Io(#[from] std::io::Error),

    #[error("json error: {0}")]
    Json(#[from] serde_json::Error),
}
