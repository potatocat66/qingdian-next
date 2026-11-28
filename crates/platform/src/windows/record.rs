//! Windows 录制：GetAsyncKeyState + 光标轮询，喂给跨平台录制状态机。
//!
//! 限制：轮询拿不到滚轮（需要低级鼠标钩子），当前不录制滚轮。

#![cfg(windows)]

use crate::record::{RecordedEvent, RecorderState, Sample, KEY_SLOTS, slot_vk};
use crate::windows::cursor_position;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::GetAsyncKeyState;

const VK_LBUTTON: u32 = 0x01;
const VK_RBUTTON: u32 = 0x02;
const VK_MBUTTON: u32 = 0x04;

/// Windows 录制器。
#[derive(Default)]
pub struct WindowsRecorder {
    state: RecorderState,
}

impl WindowsRecorder {
    pub fn new() -> Self {
        Self::default()
    }

    fn is_down(virtual_key: u32) -> bool {
        unsafe { GetAsyncKeyState(virtual_key as i32) as u16 & 0x8000 != 0 }
    }

    /// 采样一次并返回新事件。
    pub fn poll(&mut self) -> Vec<RecordedEvent> {
        let (x, y) = cursor_position();
        let mut sample = Sample {
            x,
            y,
            left: Self::is_down(VK_LBUTTON),
            right: Self::is_down(VK_RBUTTON),
            middle: Self::is_down(VK_MBUTTON),
            ctrl: Self::is_down(0x11),
            alt: Self::is_down(0x12),
            shift: Self::is_down(0x10),
            ..Sample::default()
        };
        for slot in 0..KEY_SLOTS {
            if let Some(virtual_key) = slot_vk(slot) {
                sample.keys[slot] = Self::is_down(virtual_key);
            }
        }
        self.state.feed(sample)
    }

    /// 阻塞录制直到 `stop` 置位；返回录到的全部事件。
    pub fn record_until(&mut self, stop: &AtomicBool, interval_ms: u64) -> Vec<RecordedEvent> {
        let interval = interval_ms.max(5);
        let mut events = Vec::new();
        while !stop.load(Ordering::Relaxed) {
            events.extend(self.poll());
            thread::sleep(Duration::from_millis(interval));
        }
        events
    }
}
