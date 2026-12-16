pub mod cdp;
pub mod error;
pub mod mock;
pub mod types;
pub mod windows;

use std::sync::Arc;

use async_trait::async_trait;

pub use cdp::{BrowserCdpConfig, BrowserCdpDevice, BrowserCdpMode};
pub use error::{DeviceError, Result};
pub use mock::{MockDevice, RecordedAction};
pub use types::{
    BoxRect, CaptureCapabilities, Frame, InputCapabilities, KeyCode, MouseButton,
};
pub use windows::{
    WindowsCaptureMode, WindowsInputMode, WindowsWindowConfig, WindowsWindowDevice,
};

/// Unified capture interface implemented by Browser CDP, Windows native, and Mock backends.
#[async_trait]
pub trait CaptureBackend: Send + Sync {
    fn id(&self) -> &'static str;
    fn capabilities(&self) -> CaptureCapabilities;
    async fn capture_frame(&self) -> Result<Arc<Frame>>;
}

/// Unified input interface implemented by Browser CDP, Windows native, and Mock backends.
#[async_trait]
pub trait InputBackend: Send + Sync {
    fn id(&self) -> &'static str;
    fn capabilities(&self) -> InputCapabilities;
    async fn click(&self, x: f32, y: f32, button: MouseButton) -> Result<()>;
    async fn move_to(&self, x: f32, y: f32) -> Result<()>;
    async fn drag(&self, from: (f32, f32), to: (f32, f32), duration_ms: u64) -> Result<()>;
    async fn key_tap(&self, key: KeyCode, hold_ms: u64) -> Result<()>;
    async fn key_down(&self, key: KeyCode) -> Result<()>;
    async fn key_up(&self, key: KeyCode) -> Result<()>;
    async fn scroll(&self, x: f32, y: f32, delta_y: f32) -> Result<()>;
}

/// Convenience supertrait for backends that provide both capture and input.
pub trait DeviceBackend: CaptureBackend + InputBackend {}
impl<T: CaptureBackend + InputBackend> DeviceBackend for T {}
