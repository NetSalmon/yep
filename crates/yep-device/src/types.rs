use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

/// A captured RGBA8 image frame shared via `Arc<Frame>` across vision, GUI, and MCP.
#[derive(Debug, Clone)]
pub struct Frame {
    pub width: u32,
    pub height: u32,
    /// Raw RGBA8 pixel buffer of length `width * height * 4`.
    pub rgba: Vec<u8>,
    /// Capture timestamp in milliseconds since UNIX epoch.
    pub timestamp_ms: u64,
}

impl Frame {
    pub fn new(width: u32, height: u32, rgba: Vec<u8>) -> Self {
        let timestamp_ms = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        Self {
            width,
            height,
            rgba,
            timestamp_ms,
        }
    }

    /// Create a solid-color RGBA frame (useful for tests and mocks).
    pub fn solid(width: u32, height: u32, color: [u8; 4]) -> Self {
        let mut rgba = Vec::with_capacity((width * height * 4) as usize);
        for _ in 0..(width * height) {
            rgba.extend_from_slice(&color);
        }
        Self::new(width, height, rgba)
    }

    /// Encode this frame as PNG bytes.
    pub fn to_png_bytes(&self) -> crate::Result<Vec<u8>> {
        use image::{ImageBuffer, ImageFormat, Rgba};
        use std::io::Cursor;

        let img: ImageBuffer<Rgba<u8>, _> =
            ImageBuffer::from_raw(self.width, self.height, self.rgba.clone())
                .ok_or_else(|| crate::DeviceError::Image("invalid RGBA buffer length".into()))?;
        let mut out = Cursor::new(Vec::new());
        img.write_to(&mut out, ImageFormat::Png)
            .map_err(|e| crate::DeviceError::Image(e.to_string()))?;
        Ok(out.into_inner())
    }
}

/// Resolution-adaptive bounding box in normalized coordinates (`0.0..=1.0`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct BoxRect {
    pub x: f32,
    pub y: f32,
    pub width: f32,
    pub height: f32,
}

impl BoxRect {
    pub fn normalized(x: f32, y: f32, width: f32, height: f32) -> Self {
        Self {
            x,
            y,
            width,
            height,
        }
    }

    pub fn from_pixels(x: f32, y: f32, width: f32, height: f32, frame_w: u32, frame_h: u32) -> Self {
        let fw = frame_w.max(1) as f32;
        let fh = frame_h.max(1) as f32;
        Self {
            x: x / fw,
            y: y / fh,
            width: width / fw,
            height: height / fh,
        }
    }

    /// Center point in normalized coordinates.
    pub fn center(&self) -> (f32, f32) {
        (self.x + self.width * 0.5, self.y + self.height * 0.5)
    }

    /// Convert to pixel coordinates for a target frame size.
    pub fn to_pixels(&self, frame_w: u32, frame_h: u32) -> (f32, f32, f32, f32) {
        let fw = frame_w as f32;
        let fh = frame_h as f32;
        (
            self.x * fw,
            self.y * fh,
            self.width * fw,
            self.height * fh,
        )
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct CaptureCapabilities {
    pub supports_background: bool,
    pub frame_width: u32,
    pub frame_height: u32,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct InputCapabilities {
    pub supports_background: bool,
    pub steals_focus: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum MouseButton {
    Left,
    Right,
    Middle,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct KeyCode(pub String);

impl KeyCode {
    pub fn new(key: impl Into<String>) -> Self {
        Self(key.into())
    }
}
