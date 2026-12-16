use async_trait::async_trait;
use serde::{Deserialize, Serialize};
use yep_device::{BoxRect, Frame};

use crate::{Result, VisionError};

/// Single recognized text box in normalized frame coordinates.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct OcrBox {
    pub text: String,
    pub confidence: f32,
    pub rect: BoxRect,
}

/// Pluggable OCR engine abstraction (ONNX PaddleOCR / RapidOCR / Mock).
#[async_trait]
pub trait OcrEngine: Send + Sync {
    fn id(&self) -> &'static str;
    async fn recognize(&self, frame: &Frame, region: Option<BoxRect>) -> Result<Vec<OcrBox>>;
}

/// Default placeholder when no ONNX OCR model is configured.
#[derive(Debug, Default)]
pub struct NoopOcrEngine;

#[async_trait]
impl OcrEngine for NoopOcrEngine {
    fn id(&self) -> &'static str {
        "noop"
    }

    async fn recognize(&self, _frame: &Frame, _region: Option<BoxRect>) -> Result<Vec<OcrBox>> {
        Err(VisionError::OcrUnavailable(
            "no ONNX OCR model configured; configure PaddleOCR/RapidOCR models or use MockOcrEngine in tests".into(),
        ))
    }
}

/// Deterministic OCR engine for offline testing and CI.
#[derive(Debug, Clone)]
pub struct MockOcrEngine {
    results: Vec<OcrBox>,
}

impl MockOcrEngine {
    pub fn new(results: Vec<OcrBox>) -> Self {
        Self { results }
    }
}

#[async_trait]
impl OcrEngine for MockOcrEngine {
    fn id(&self) -> &'static str {
        "mock"
    }

    async fn recognize(&self, _frame: &Frame, region: Option<BoxRect>) -> Result<Vec<OcrBox>> {
        match region {
            None => Ok(self.results.clone()),
            Some(r) => Ok(self
                .results
                .iter()
                .filter(|b| {
                    let (cx, cy) = b.rect.center();
                    cx >= r.x && cx <= r.x + r.width && cy >= r.y && cy <= r.y + r.height
                })
                .cloned()
                .collect()),
        }
    }
}
