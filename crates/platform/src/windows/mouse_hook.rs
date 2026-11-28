//! Windows 低级鼠标钩子：捕获滚轮事件（轮询拿不到滚轮）。

#![cfg(windows)]

use std::sync::mpsc::channel;
use std::sync::{Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::Duration;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, GetMessageW, PostThreadMessageW, SetWindowsHookExW, UnhookWindowsHookEx,
    MSLLHOOKSTRUCT, MSG, WH_MOUSE_LL, WM_MOUSEWHEEL, WM_QUIT,
};

/// 滚轮事件（delta 正数向上）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WheelEvent {
    pub delta: i32,
    pub x: i32,
    pub y: i32,
}

static EVENTS: OnceLock<Mutex<Vec<WheelEvent>>> = OnceLock::new();

fn events() -> &'static Mutex<Vec<WheelEvent>> {
    EVENTS.get_or_init(|| Mutex::new(Vec::new()))
}

unsafe extern "system" fn hook_proc(code: i32, wparam: usize, lparam: isize) -> isize {
    if code >= 0 && wparam == WM_MOUSEWHEEL as usize {
        let info = &*(lparam as *const MSLLHOOKSTRUCT);
        let delta = ((info.mouseData >> 16) & 0xFFFF) as u16 as i16 as i32;
        let event = WheelEvent {
            delta,
            x: info.pt.x,
            y: info.pt.y,
        };
        if let Ok(mut lock) = events().lock() {
            lock.push(event);
        }
    }
    CallNextHookEx(std::ptr::null_mut(), code, wparam, lparam)
}

/// 滚轮钩子（Drop 时卸载并结束线程）。
pub struct WheelHook {
    thread_id: u32,
    handle: Option<JoinHandle<()>>,
}

impl WheelHook {
    pub fn start() -> Result<Self, String> {
        let (sender, receiver) = channel::<u32>();
        let handle = thread::Builder::new()
            .name("qingdian-mouse-hook".into())
            .spawn(move || {
                unsafe {
                    let module = GetModuleHandleW(std::ptr::null());
                    let hook = SetWindowsHookExW(WH_MOUSE_LL, Some(hook_proc), module, 0);
                    if hook.is_null() {
                        let _ = sender.send(0);
                        return;
                    }
                    let thread_id = GetCurrentThreadId();
                    let _ = sender.send(thread_id);

                    let mut message: MSG = std::mem::zeroed();
                    while GetMessageW(&mut message, std::ptr::null_mut(), 0, 0) > 0 {}

                    UnhookWindowsHookEx(hook);
                }
            })
            .map_err(|error| format!("创建鼠标钩子线程失败：{}", error))?;

        let thread_id = receiver
            .recv_timeout(Duration::from_secs(3))
            .map_err(|_| "鼠标钩子线程启动超时".to_string())?;
        if thread_id == 0 {
            return Err("安装低级鼠标钩子失败".to_string());
        }

        Ok(Self {
            thread_id,
            handle: Some(handle),
        })
    }

    /// 取出自上次调用以来的滚轮事件。
    pub fn drain(&self) -> Vec<WheelEvent> {
        match events().lock() {
            Ok(mut lock) => std::mem::take(&mut *lock),
            Err(_) => Vec::new(),
        }
    }
}

impl Drop for WheelHook {
    fn drop(&mut self) {
        unsafe {
            PostThreadMessageW(self.thread_id, WM_QUIT, 0, 0);
        }
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
    }
}

