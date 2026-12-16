use std::sync::Arc;

use async_trait::async_trait;
use serde::{Deserialize, Serialize};

use crate::{
    CaptureBackend, CaptureCapabilities, DeviceError, Frame, InputBackend, InputCapabilities,
    KeyCode, MouseButton, Result,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowsCaptureMode {
    #[default]
    Auto,
    Wgc,
    BitBlt,
    Dxgi,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum WindowsInputMode {
    #[default]
    PostMessage,
    SendInput,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct WindowsWindowConfig {
    #[serde(default)]
    pub process_names: Vec<String>,
    pub title_contains: Option<String>,
    #[serde(default)]
    pub capture_mode: WindowsCaptureMode,
    #[serde(default)]
    pub input_mode: WindowsInputMode,
}

/// Native Windows desktop/game window capture & input backend.
///
/// On non-Windows platforms, `connect()` returns `DeviceError::PlatformNotSupported`
/// so shared code compiles and tests cleanly on Linux/macOS.
pub struct WindowsWindowDevice {
    #[cfg(target_os = "windows")]
    hwnd: isize,
    #[cfg(target_os = "windows")]
    input_mode: WindowsInputMode,
    #[cfg(not(target_os = "windows"))]
    _private: (),
}

impl WindowsWindowDevice {
    #[cfg(not(target_os = "windows"))]
    pub fn connect(_config: WindowsWindowConfig) -> Result<Self> {
        Err(DeviceError::PlatformNotSupported(
            "windows_window backend is only available on Windows; use browser_cdp on Linux/macOS"
                .to_string(),
        ))
    }

    #[cfg(target_os = "windows")]
    pub fn connect(config: WindowsWindowConfig) -> Result<Self> {
        let hwnd = win32_impl::find_window(&config)?;
        Ok(Self {
            hwnd,
            input_mode: config.input_mode,
        })
    }
}

#[async_trait]
impl CaptureBackend for WindowsWindowDevice {
    fn id(&self) -> &'static str {
        "windows_window"
    }

    fn capabilities(&self) -> CaptureCapabilities {
        #[cfg(target_os = "windows")]
        {
            let (w, h) = win32_impl::client_size(self.hwnd).unwrap_or((0, 0));
            CaptureCapabilities {
                supports_background: true,
                frame_width: w,
                frame_height: h,
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            CaptureCapabilities {
                supports_background: false,
                frame_width: 0,
                frame_height: 0,
            }
        }
    }

    async fn capture_frame(&self) -> Result<Arc<Frame>> {
        #[cfg(target_os = "windows")]
        {
            let hwnd = self.hwnd;
            tokio::task::spawn_blocking(move || win32_impl::capture_hwnd(hwnd))
                .await
                .map_err(|e| DeviceError::Image(e.to_string()))?
                .map(Arc::new)
        }
        #[cfg(not(target_os = "windows"))]
        {
            Err(DeviceError::PlatformNotSupported(
                "windows_window capture is only supported on Windows".to_string(),
            ))
        }
    }
}

#[async_trait]
impl InputBackend for WindowsWindowDevice {
    fn id(&self) -> &'static str {
        "windows_window"
    }

    fn capabilities(&self) -> InputCapabilities {
        #[cfg(target_os = "windows")]
        {
            let bg = matches!(self.input_mode, WindowsInputMode::PostMessage);
            InputCapabilities {
                supports_background: bg,
                steals_focus: !bg,
            }
        }
        #[cfg(not(target_os = "windows"))]
        {
            InputCapabilities {
                supports_background: false,
                steals_focus: false,
            }
        }
    }

    async fn click(&self, x: f32, y: f32, button: MouseButton) -> Result<()> {
        #[cfg(target_os = "windows")]
        {
            win32_impl::click(self.hwnd, self.input_mode, x, y, button)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (x, y, button);
            Err(DeviceError::PlatformNotSupported(
                "windows_window input is only supported on Windows".to_string(),
            ))
        }
    }

    async fn move_to(&self, x: f32, y: f32) -> Result<()> {
        #[cfg(target_os = "windows")]
        {
            win32_impl::move_to(self.hwnd, self.input_mode, x, y)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (x, y);
            Err(DeviceError::PlatformNotSupported(
                "windows_window input is only supported on Windows".to_string(),
            ))
        }
    }

    async fn drag(&self, from: (f32, f32), to: (f32, f32), duration_ms: u64) -> Result<()> {
        #[cfg(target_os = "windows")]
        {
            win32_impl::move_to(self.hwnd, self.input_mode, from.0, from.1)?;
            win32_impl::click(self.hwnd, self.input_mode, to.0, to.1, MouseButton::Left)?;
            let _ = duration_ms;
            Ok(())
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (from, to, duration_ms);
            Err(DeviceError::PlatformNotSupported(
                "windows_window input is only supported on Windows".to_string(),
            ))
        }
    }

    async fn key_tap(&self, key: KeyCode, hold_ms: u64) -> Result<()> {
        self.key_down(key.clone()).await?;
        if hold_ms > 0 {
            tokio::time::sleep(std::time::Duration::from_millis(hold_ms)).await;
        }
        self.key_up(key).await
    }

    async fn key_down(&self, key: KeyCode) -> Result<()> {
        #[cfg(target_os = "windows")]
        {
            win32_impl::key_event(self.hwnd, self.input_mode, &key.0, true)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = key;
            Err(DeviceError::PlatformNotSupported(
                "windows_window input is only supported on Windows".to_string(),
            ))
        }
    }

    async fn key_up(&self, key: KeyCode) -> Result<()> {
        #[cfg(target_os = "windows")]
        {
            win32_impl::key_event(self.hwnd, self.input_mode, &key.0, false)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = key;
            Err(DeviceError::PlatformNotSupported(
                "windows_window input is only supported on Windows".to_string(),
            ))
        }
    }

    async fn scroll(&self, x: f32, y: f32, delta_y: f32) -> Result<()> {
        #[cfg(target_os = "windows")]
        {
            win32_impl::scroll(self.hwnd, x, y, delta_y)
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = (x, y, delta_y);
            Err(DeviceError::PlatformNotSupported(
                "windows_window input is only supported on Windows".to_string(),
            ))
        }
    }
}

#[cfg(target_os = "windows")]
mod win32_impl {
    use std::ffi::OsString;
    use std::os::windows::ffi::OsStringExt;

    use windows_sys::Win32::Foundation::{BOOL, HWND, LPARAM, RECT, WPARAM};
    use windows_sys::Win32::Graphics::Gdi::{
        CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
        ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS,
    };
    use windows_sys::Win32::Storage::Xps::PrintWindow;
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetClientRect, GetWindowTextLengthW, GetWindowTextW, IsWindowVisible,
        PostMessageW, WM_KEYDOWN, WM_KEYUP, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MBUTTONDOWN,
        WM_MBUTTONUP, WM_MOUSEMOVE, WM_MOUSEWHEEL, WM_RBUTTONDOWN, WM_RBUTTONUP,
    };

    use super::*;

    const PW_RENDERFULLCONTENT: u32 = 0x00000002;

    struct SearchCtx {
        title_contains: Option<String>,
        found: Option<HWND>,
    }

    unsafe extern "system" fn enum_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
        let ctx = unsafe { &mut *(lparam as *mut SearchCtx) };
        if unsafe { IsWindowVisible(hwnd) } == 0 {
            return 1;
        }
        let len = unsafe { GetWindowTextLengthW(hwnd) };
        if len <= 0 {
            return 1;
        }
        let mut buf = vec![0u16; (len + 1) as usize];
        let written = unsafe { GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32) };
        if written <= 0 {
            return 1;
        }
        let title = OsString::from_wide(&buf[..written as usize])
            .to_string_lossy()
            .to_string();

        if let Some(ref needle) = ctx.title_contains {
            if title.to_lowercase().contains(&needle.to_lowercase()) {
                ctx.found = Some(hwnd);
                return 0;
            }
        }
        1
    }

    pub fn find_window(config: &WindowsWindowConfig) -> Result<isize> {
        let mut ctx = SearchCtx {
            title_contains: config.title_contains.clone(),
            found: None,
        };
        unsafe {
            EnumWindows(Some(enum_cb), &mut ctx as *mut SearchCtx as LPARAM);
        }
        ctx.found.map(|h| h as isize).ok_or_else(|| {
            DeviceError::WindowNotFound(format!("title={:?}", config.title_contains))
        })
    }

    pub fn client_size(hwnd: isize) -> Result<(u32, u32)> {
        let mut rect = RECT {
            left: 0,
            top: 0,
            right: 0,
            bottom: 0,
        };
        if unsafe { GetClientRect(hwnd as HWND, &mut rect) } == 0 {
            return Err(DeviceError::WindowNotFound("GetClientRect failed".into()));
        }
        Ok((
            (rect.right - rect.left).max(0) as u32,
            (rect.bottom - rect.top).max(0) as u32,
        ))
    }

    pub fn capture_hwnd(hwnd: isize) -> Result<Frame> {
        let (w, h) = client_size(hwnd)?;
        if w == 0 || h == 0 {
            return Err(DeviceError::Image("window client area is 0x0".into()));
        }
        unsafe {
            let hdc_win = GetDC(hwnd as HWND);
            let hdc_mem = CreateCompatibleDC(hdc_win);
            let hbm = CreateCompatibleBitmap(hdc_win, w as i32, h as i32);
            let old = SelectObject(hdc_mem, hbm);

            let _ = PrintWindow(hwnd as HWND, hdc_mem, PW_RENDERFULLCONTENT);

            let mut bmi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w as i32,
                    biHeight: -(h as i32), // top-down DIB
                    biPlanes: 1,
                    biBitCount: 32,
                    biCompression: BI_RGB,
                    biSizeImage: 0,
                    biXPelsPerMeter: 0,
                    biYPelsPerMeter: 0,
                    biClrUsed: 0,
                    biClrImportant: 0,
                },
                bmiColors: [std::mem::zeroed(); 1],
            };

            let mut bgra = vec![0u8; (w * h * 4) as usize];
            GetDIBits(
                hdc_mem,
                hbm,
                0,
                h,
                bgra.as_mut_ptr() as *mut _,
                &mut bmi,
                DIB_RGB_COLORS,
            );

            SelectObject(hdc_mem, old);
            DeleteObject(hbm);
            DeleteDC(hdc_mem);
            ReleaseDC(hwnd as HWND, hdc_win);

            // Convert BGRA -> RGBA
            for chunk in bgra.chunks_exact_mut(4) {
                chunk.swap(0, 2);
                chunk[3] = 255;
            }
            Ok(Frame::new(w, h, bgra))
        }
    }

    fn make_lparam(hwnd: isize, x: f32, y: f32) -> Result<LPARAM> {
        let (w, h) = client_size(hwnd)?;
        let px = if (0.0..=1.0).contains(&x) {
            (x * w as f32).round() as i32
        } else {
            x.round() as i32
        };
        let py = if (0.0..=1.0).contains(&y) {
            (y * h as f32).round() as i32
        } else {
            y.round() as i32
        };
        Ok(((py & 0xffff) << 16 | (px & 0xffff)) as LPARAM)
    }

    pub fn click(
        hwnd: isize,
        _mode: WindowsInputMode,
        x: f32,
        y: f32,
        button: MouseButton,
    ) -> Result<()> {
        let lp = make_lparam(hwnd, x, y)?;
        let (down, up, wparam) = match button {
            MouseButton::Left => (WM_LBUTTONDOWN, WM_LBUTTONUP, 1usize),
            MouseButton::Right => (WM_RBUTTONDOWN, WM_RBUTTONUP, 2usize),
            MouseButton::Middle => (WM_MBUTTONDOWN, WM_MBUTTONUP, 16usize),
        };
        unsafe {
            PostMessageW(hwnd as HWND, WM_MOUSEMOVE, 0, lp);
            PostMessageW(hwnd as HWND, down, wparam, lp);
            PostMessageW(hwnd as HWND, up, 0, lp);
        }
        Ok(())
    }

    pub fn move_to(hwnd: isize, _mode: WindowsInputMode, x: f32, y: f32) -> Result<()> {
        let lp = make_lparam(hwnd, x, y)?;
        unsafe {
            PostMessageW(hwnd as HWND, WM_MOUSEMOVE, 0, lp);
        }
        Ok(())
    }

    pub fn key_event(hwnd: isize, _mode: WindowsInputMode, key: &str, down: bool) -> Result<()> {
        let vk = map_vk(key);
        let msg = if down { WM_KEYDOWN } else { WM_KEYUP };
        unsafe {
            PostMessageW(hwnd as HWND, msg, vk as WPARAM, 0);
        }
        Ok(())
    }

    pub fn scroll(hwnd: isize, x: f32, y: f32, delta_y: f32) -> Result<()> {
        let lp = make_lparam(hwnd, x, y)?;
        let delta = ((-delta_y).round() as i16 as u16 as usize) << 16;
        unsafe {
            PostMessageW(hwnd as HWND, WM_MOUSEWHEEL, delta, lp);
        }
        Ok(())
    }

    fn map_vk(key: &str) -> u32 {
        match key.to_lowercase().as_str() {
            "enter" | "return" => 0x0D,
            "escape" | "esc" => 0x1B,
            "space" | " " => 0x20,
            "tab" => 0x09,
            "f" => 0x46,
            s if s.len() == 1 => s.as_bytes()[0].to_ascii_uppercase() as u32,
            _ => 0x20,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(not(target_os = "windows"))]
    #[test]
    fn non_windows_returns_platform_not_supported() {
        let err = WindowsWindowDevice::connect(WindowsWindowConfig::default())
            .err()
            .expect("should return PlatformNotSupported on Linux");
        assert!(matches!(err, DeviceError::PlatformNotSupported(_)));
    }
}
