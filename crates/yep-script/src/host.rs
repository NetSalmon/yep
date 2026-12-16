use std::collections::HashMap;
use std::sync::Arc;

use async_trait::async_trait;
use serde_json::Value;
use yep_device::{BoxRect, Frame, KeyCode, MouseButton};
use yep_vision::{ColorProbe, ColorRange, MatchOptions, MatchResult, OcrBox};

use crate::Result;

/// Host capability bridge injected by `yep-core` into the scripting engine.
#[async_trait]
pub trait ScriptHost: Send + Sync {
    fn log(&self, level: &str, message: &str, data: Option<Value>);
    fn draw_debug_box(&self, rect: BoxRect, label: Option<String>, color: Option<String>);
    async fn notify(&self, message: &str) -> Result<()>;
    async fn capture_frame(&self) -> Result<Arc<Frame>>;
    fn save_screenshot(&self, name: &str, frame: &Frame) -> Result<String>;
    async fn click(&self, x: f32, y: f32, button: MouseButton) -> Result<()>;
    async fn move_to(&self, x: f32, y: f32) -> Result<()>;
    async fn drag(&self, from: (f32, f32), to: (f32, f32), duration_ms: u64) -> Result<()>;
    async fn key_tap(&self, key: KeyCode, hold_ms: u64) -> Result<()>;
    async fn scroll(&self, x: f32, y: f32, delta_y: f32) -> Result<()>;
    async fn find_features(&self, name: &str, opts: MatchOptions) -> Result<Vec<MatchResult>>;
    async fn color_ratio(&self, region: BoxRect, range: ColorRange) -> Result<f32>;
    async fn find_color_bounds(
        &self,
        range: ColorRange,
        region: Option<BoxRect>,
    ) -> Result<Option<BoxRect>>;
    async fn sample_grid(
        &self,
        grid_box: BoxRect,
        rows: usize,
        cols: usize,
        probes: Vec<ColorProbe>,
    ) -> Result<Vec<HashMap<String, f32>>>;
    async fn ocr_read(&self, region: Option<BoxRect>) -> Result<Vec<OcrBox>>;
}
