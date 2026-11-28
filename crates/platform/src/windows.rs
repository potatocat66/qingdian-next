//! Windows 平台实现：输入注入、光标、屏幕尺寸、GDI 截图、找色、录制。

#![cfg(windows)]

pub mod mouse_hook;
pub mod record;

use crate::{BackendKind, Capabilities, InputBackend, ScreenBackend, SessionKind};
use qingdian_core::MouseButton;
use windows_sys::Win32::Graphics::Gdi::{
    BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GetDC, GetDIBits,
    ReleaseDC, SelectObject, BITMAPINFO, BITMAPINFOHEADER, BI_RGB, DIB_RGB_COLORS, HGDIOBJ,
    SRCCOPY,
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    MapVirtualKeyW, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, INPUT_MOUSE, KEYBDINPUT,
    KEYEVENTF_KEYUP, KEYEVENTF_SCANCODE, MAPVK_VK_TO_VSC, MOUSEINPUT, MOUSEEVENTF_ABSOLUTE,
    MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP, MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP,
    MOUSEEVENTF_MOVE, MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP, MOUSEEVENTF_WHEEL,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN,
};

/// Windows 输入后端（SendInput，带扫描码以兼容游戏）。
pub struct WindowsInput;

impl InputBackend for WindowsInput {
    fn click(&self, x: i32, y: i32, button: MouseButton) -> Result<(), String> {
        self.move_to(x, y)?;
        let (down, up) = match button {
            MouseButton::Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
            MouseButton::Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
            MouseButton::Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
        };
        send_mouse(0, 0, 0, down)?;
        send_mouse(0, 0, 0, up)
    }

    fn move_to(&self, x: i32, y: i32) -> Result<(), String> {
        let (width, height) = screen_size();
        // SendInput 的绝对坐标使用 0..65535 归一化
        let nx = ((x as i64 * 65535) / (width.max(1) as i64).max(1)) as i32;
        let ny = ((y as i64 * 65535) / (height.max(1) as i64).max(1)) as i32;
        send_mouse(nx, ny, 0, MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE)
    }

    fn key(&self, virtual_key: u32, modifiers: u32) -> Result<(), String> {
        // 依次按下修饰键
        let mut pressed = Vec::new();
        if modifiers & 2 != 0 {
            pressed.push(0x11u16); // Ctrl
        }
        if modifiers & 1 != 0 {
            pressed.push(0x12u16); // Alt
        }
        if modifiers & 4 != 0 {
            pressed.push(0x10u16); // Shift
        }
        for key in &pressed {
            send_key(*key, false)?;
        }
        send_key(virtual_key as u16, false)?;
        send_key(virtual_key as u16, true)?;
        for key in pressed.iter().rev() {
            send_key(*key, true)?;
        }
        Ok(())
    }

    fn scroll(&self, up: bool, notches: i32) -> Result<(), String> {
        let delta = if up { 120 } else { -120 } * notches.max(1);
        send_mouse(0, 0, delta as u32, MOUSEEVENTF_WHEEL)
    }

    fn cursor(&self) -> (i32, i32) {
        cursor_position()
    }

    fn button_down(&self, button: MouseButton) -> Result<(), String> {
        let flag = match button {
            MouseButton::Left => MOUSEEVENTF_LEFTDOWN,
            MouseButton::Right => MOUSEEVENTF_RIGHTDOWN,
            MouseButton::Middle => MOUSEEVENTF_MIDDLEDOWN,
        };
        send_mouse(0, 0, 0, flag)
    }

    fn button_up(&self, button: MouseButton) -> Result<(), String> {
        let flag = match button {
            MouseButton::Left => MOUSEEVENTF_LEFTUP,
            MouseButton::Right => MOUSEEVENTF_RIGHTUP,
            MouseButton::Middle => MOUSEEVENTF_MIDDLEUP,
        };
        send_mouse(0, 0, 0, flag)
    }

    fn release_all(&self) -> Result<(), String> {
        send_mouse(0, 0, 0, MOUSEEVENTF_LEFTUP)?;
        send_mouse(0, 0, 0, MOUSEEVENTF_RIGHTUP)?;
        send_mouse(0, 0, 0, MOUSEEVENTF_MIDDLEUP)?;
        Ok(())
    }

    fn beep(&self, kind: u32) {
        let frequency = match kind {
            16 => 620,
            32 => 760,
            48 => 1020,
            _ => 880,
        };
        unsafe {
            windows_sys::Win32::System::Diagnostics::Debug::Beep(frequency, 25);
        }
    }
}

fn send_mouse(dx: i32, dy: i32, data: u32, flags: u32) -> Result<(), String> {
    let input = INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT {
                dx,
                dy,
                mouseData: data,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    send(&input)
}

fn send_key(vk: u16, up: bool) -> Result<(), String> {
    let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16;
    let mut flags = KEYEVENTF_SCANCODE;
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: 0,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: 0,
            },
        },
    };
    send(&input)
}

fn send(input: &INPUT) -> Result<(), String> {
    let sent = unsafe { SendInput(1, input as *const INPUT, std::mem::size_of::<INPUT>() as i32) };
    if sent == 1 {
        Ok(())
    } else {
        Err("SendInput 失败（可能被 UIPI 拦截，需要管理员权限）".to_string())
    }
}

/// 当前光标位置。
pub fn cursor_position() -> (i32, i32) {
    let mut point = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
    let ok = unsafe { GetCursorPos(&mut point) };
    if ok != 0 {
        (point.x, point.y)
    } else {
        (0, 0)
    }
}

/// 主屏尺寸。
pub fn screen_size() -> (i32, i32) {
    unsafe {
        (
            GetSystemMetrics(SM_CXSCREEN).max(1),
            GetSystemMetrics(SM_CYSCREEN).max(1),
        )
    }
}

/// Windows 屏幕能力。
pub struct WindowsScreen;

impl ScreenBackend for WindowsScreen {
    fn size(&self) -> (i32, i32) {
        screen_size()
    }
}

/// 屏幕捕获的原始像素（BGRA，行优先）。
pub struct CapturedScreen {
    pub width: i32,
    pub height: i32,
    pub pixels: Vec<u8>,
}

/// 用 GDI BitBlt 截取主屏（暂不支持指定区域）。
pub fn capture_screen() -> Result<CapturedScreen, String> {
    let (width, height) = screen_size();
    unsafe {
        let screen_dc = GetDC(std::ptr::null_mut());
        if screen_dc.is_null() {
            return Err("GetDC 失败".into());
        }
        let memory_dc = CreateCompatibleDC(screen_dc);
        let bitmap = CreateCompatibleBitmap(screen_dc, width, height);
        let old = SelectObject(memory_dc, bitmap as HGDIOBJ);

        let copied = BitBlt(memory_dc, 0, 0, width, height, screen_dc, 0, 0, SRCCOPY);
        if copied == 0 {
            SelectObject(memory_dc, old);
            DeleteObject(bitmap as HGDIOBJ);
            DeleteDC(memory_dc);
            ReleaseDC(std::ptr::null_mut(), screen_dc);
            return Err("BitBlt 失败".into());
        }

        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER {
            biSize: std::mem::size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: width,
            biHeight: -height, // 负数 = 自顶向下
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB,
            ..std::mem::zeroed()
        };

        let mut pixels = vec![0u8; (width * height * 4) as usize];
        let lines = GetDIBits(
            memory_dc,
            bitmap,
            0,
            height as u32,
            pixels.as_mut_ptr() as *mut _,
            &mut info,
            DIB_RGB_COLORS,
        );

        SelectObject(memory_dc, old);
        DeleteObject(bitmap as HGDIOBJ);
        DeleteDC(memory_dc);
        ReleaseDC(std::ptr::null_mut(), screen_dc);

        if lines == 0 {
            return Err("GetDIBits 失败".into());
        }
        Ok(CapturedScreen {
            width,
            height,
            pixels,
        })
    }
}

fn bgra_at(screen: &CapturedScreen, x: i32, y: i32) -> Option<(u8, u8, u8)> {
    if x < 0 || y < 0 || x >= screen.width || y >= screen.height {
        return None;
    }
    let index = ((y * screen.width + x) * 4) as usize;
    Some((screen.pixels[index + 2], screen.pixels[index + 1], screen.pixels[index]))
}

/// 在截图里查找第一个颜色（容差为每通道 ±tolerance）。
pub fn find_color(
    screen: &CapturedScreen,
    target: (u8, u8, u8),
    tolerance: i32,
) -> Option<(i32, i32)> {
    let tolerance = tolerance.clamp(0, 255);
    for y in 0..screen.height {
        for x in 0..screen.width {
            if let Some((r, g, b)) = bgra_at(screen, x, y) {
                if (r as i32 - target.0 as i32).abs() <= tolerance
                    && (g as i32 - target.1 as i32).abs() <= tolerance
                    && (b as i32 - target.2 as i32).abs() <= tolerance
                {
                    return Some((x, y));
                }
            }
        }
    }
    None
}

/// 解析 `#RRGGBB`。
pub fn parse_hex_color(text: &str) -> Option<(u8, u8, u8)> {
    let value = text.strip_prefix('#')?;
    if value.len() != 6 {
        return None;
    }
    let r = u8::from_str_radix(&value[0..2], 16).ok()?;
    let g = u8::from_str_radix(&value[2..4], 16).ok()?;
    let b = u8::from_str_radix(&value[4..6], 16).ok()?;
    Some((r, g, b))
}

/// Windows 能力探测。
pub fn capabilities() -> Capabilities {
    Capabilities {
        session: SessionKind::Windows,
        input: BackendKind::WindowsSendInput,
        record: BackendKind::WindowsSendInput,
        hotkey: BackendKind::WindowsSendInput,
        screen: BackendKind::WindowsSendInput,
        notes: Vec::new(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic() -> CapturedScreen {
        // 2x2 且为 BGRA：左上红、右上绿、左下蓝、右下白
        CapturedScreen {
            width: 2,
            height: 2,
            pixels: vec![
                0, 0, 255, 255, // 红
                0, 255, 0, 255, // 绿
                255, 0, 0, 255, // 蓝
                255, 255, 255, 255, // 白
            ],
        }
    }

    #[test]
    fn finds_exact_color() {
        let screen = synthetic();
        assert_eq!(find_color(&screen, (0, 255, 0), 0), Some((1, 0)));
        assert_eq!(find_color(&screen, (255, 0, 0), 0), Some((0, 0)));
        assert_eq!(find_color(&screen, (1, 2, 3), 0), None);
    }

    #[test]
    fn tolerance_and_bounds() {
        let screen = synthetic();
        assert_eq!(find_color(&screen, (250, 5, 5), 10), Some((0, 0)));
        assert_eq!(bgra_at(&screen, -1, 0), None);
        assert_eq!(bgra_at(&screen, 2, 0), None);
    }

    #[test]
    fn hex_parsing() {
        assert_eq!(parse_hex_color("#12AB34"), Some((0x12, 0xAB, 0x34)));
        assert_eq!(parse_hex_color("12AB34"), None);
        assert_eq!(parse_hex_color("#GGGGGG"), None);
    }

    #[test]
    fn screen_size_is_positive() {
        let (width, height) = screen_size();
        assert!(width > 0 && height > 0);
    }
}
#[cfg(test)]
mod integration_tests {
    use super::*;
    use crate::clicker::{ClickConfig, ClickEngine, ClickPosition, ClickMode};

    /// 真实点击测试：会在屏幕左上角 (10,10) 连点 2 次（安全位置）。
    /// 手动运行：cargo test -p qingdian-platform clicker_real_input -- --ignored
    #[test]
    #[ignore = "会真实移动并点击鼠标"]
    fn clicker_real_input() {
        let config = ClickConfig {
            mode: ClickMode::Single,
            interval_ms: 20,
            limit: 2,
            position: ClickPosition::Fixed { x: 10, y: 10 },
            beep: false,
            ..ClickConfig::default()
        };
        let mut engine = ClickEngine::start(config, Box::new(WindowsInput));
        for _ in 0..200 {
            let snapshot = engine.snapshot();
            if !snapshot.running {
                assert_eq!(snapshot.count, 2, "应完成 2 次真实点击");
                engine.stop();
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        engine.stop();
        panic!("连点未在预期时间内停止");
    }
}


