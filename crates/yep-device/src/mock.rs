use std::path::Path;
use std::sync::{Arc, Mutex};

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::{
    CaptureBackend, CaptureCapabilities, DeviceError, Frame, InputBackend, InputCapabilities,
    KeyCode, MouseButton, Result,
};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum RecordedAction {
    Click {
        x: f32,
        y: f32,
        button: MouseButton,
    },
    MoveTo {
        x: f32,
        y: f32,
    },
    Drag {
        from: (f32, f32),
        to: (f32, f32),
        duration_ms: u64,
    },
    KeyTap {
        key: String,
        hold_ms: u64,
    },
    KeyDown {
        key: String,
    },
    KeyUp {
        key: String,
    },
    Scroll {
        x: f32,
        y: f32,
        delta_y: f32,
    },
}

/// Offline / test device backend backed by an in-memory frame and action recorder.
pub struct MockDevice {
    frame: Mutex<Arc<Frame>>,
    actions: Mutex<Vec<RecordedAction>>,
}

impl MockDevice {
    pub fn new(width: u32, height: u32) -> Self {
        Self {
            frame: Mutex::new(Arc::new(Frame::solid(width, height, [30, 30, 40, 255]))),
            actions: Mutex::new(Vec::new()),
        }
    }

    pub fn from_image(path: impl AsRef<Path>) -> Result<Self> {
        let img = image::open(path.as_ref())
            .map_err(|e| DeviceError::Image(e.to_string()))?
            .to_rgba8();
        let (w, h) = img.dimensions();
        Ok(Self {
            frame: Mutex::new(Arc::new(Frame::new(w, h, img.into_raw()))),
            actions: Mutex::new(Vec::new()),
        })
    }

    pub fn set_frame(&self, frame: Arc<Frame>) {
        *self.frame.lock().unwrap() = frame;
    }

    pub fn recorded_actions(&self) -> Vec<RecordedAction> {
        self.actions.lock().unwrap().clone()
    }

    pub fn clear_actions(&self) {
        self.actions.lock().unwrap().clear();
    }
}

#[async_trait]
impl CaptureBackend for MockDevice {
    fn id(&self) -> &'static str {
        "mock"
    }

    fn capabilities(&self) -> CaptureCapabilities {
        let f = self.frame.lock().unwrap();
        CaptureCapabilities {
            supports_background: true,
            frame_width: f.width,
            frame_height: f.height,
        }
    }

    async fn capture_frame(&self) -> Result<Arc<Frame>> {
        Ok(self.frame.lock().unwrap().clone())
    }
}

#[async_trait]
impl InputBackend for MockDevice {
    fn id(&self) -> &'static str {
        "mock"
    }

    fn capabilities(&self) -> InputCapabilities {
        InputCapabilities {
            supports_background: true,
            steals_focus: false,
        }
    }

    async fn click(&self, x: f32, y: f32, button: MouseButton) -> Result<()> {
        self.actions
            .lock()
            .unwrap()
            .push(RecordedAction::Click { x, y, button });
        Ok(())
    }

    async fn move_to(&self, x: f32, y: f32) -> Result<()> {
        self.actions
            .lock()
            .unwrap()
            .push(RecordedAction::MoveTo { x, y });
        Ok(())
    }

    async fn drag(&self, from: (f32, f32), to: (f32, f32), duration_ms: u64) -> Result<()> {
        self.actions.lock().unwrap().push(RecordedAction::Drag {
            from,
            to,
            duration_ms,
        });
        Ok(())
    }

    async fn key_tap(&self, key: KeyCode, hold_ms: u64) -> Result<()> {
        self.actions.lock().unwrap().push(RecordedAction::KeyTap {
            key: key.0,
            hold_ms,
        });
        Ok(())
    }

    async fn key_down(&self, key: KeyCode) -> Result<()> {
        self.actions
            .lock()
            .unwrap()
            .push(RecordedAction::KeyDown { key: key.0 });
        Ok(())
    }

    async fn key_up(&self, key: KeyCode) -> Result<()> {
        self.actions
            .lock()
            .unwrap()
            .push(RecordedAction::KeyUp { key: key.0 });
        Ok(())
    }

    async fn scroll(&self, x: f32, y: f32, delta_y: f32) -> Result<()> {
        self.actions
            .lock()
            .unwrap()
            .push(RecordedAction::Scroll { x, y, delta_y });
        Ok(())
    }
}
