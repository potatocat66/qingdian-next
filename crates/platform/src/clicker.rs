//! 连点引擎：与平台无关的连点线程。
//!
//! 通过 `InputBackend` 注入点击，便于 Windows/Linux/Android 复用同一套逻辑。

use crate::InputBackend;
use qingdian_core::MouseButton;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::cell::RefCell;
use std::sync::Arc;
use std::thread::{self, JoinHandle};
use std::time::Duration;

/// 点击模式。
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClickMode {
    Single,
    Double,
    Hold,
    Alternate,
    Burst,
}

/// 点击位置：当前位置或固定坐标。
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ClickPosition {
    Current,
    Fixed { x: i32, y: i32 },
}

/// 连点配置。
#[derive(Debug, Clone, Copy, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClickConfig {
    pub interval_ms: u64,
    pub limit: u64,
    pub button: MouseButton,
    pub mode: ClickMode,
    pub jitter_ms: u32,
    pub jitter_px: i32,
    pub double_gap_ms: u64,
    pub hold_ms: u64,
    pub burst_count: u32,
    pub burst_pause_ms: u64,
    pub position: ClickPosition,
    /// 每次点击后播放提示音（由平台后端实现）。
    pub beep: bool,
    /// 提示音种类（旧版 BeepKind：16/32/48/64）。
    pub beep_kind: u32,
}

impl Default for ClickConfig {
    fn default() -> Self {
        Self {
            interval_ms: 100,
            limit: 0,
            button: MouseButton::Left,
            mode: ClickMode::Single,
            jitter_ms: 0,
            jitter_px: 0,
            double_gap_ms: 60,
            hold_ms: 300,
            burst_count: 5,
            burst_pause_ms: 1000,
            position: ClickPosition::Current,
            beep: false,
            beep_kind: 64,
        }
    }
}

/// 运行状态快照。
#[derive(Debug, Clone, Copy)]
pub struct ClickSnapshot {
    pub running: bool,
    pub count: u64,
}

/// 连点线程句柄。
pub struct ClickEngine {
    stop: Arc<AtomicBool>,
    running: Arc<AtomicBool>,
    count: Arc<AtomicU64>,
    handle: Option<JoinHandle<()>>,
}

impl ClickEngine {
    /// 启动连点；`backend` 由调用方注入（WindowsSendInput / X11 / Android）。
    pub fn start(config: ClickConfig, backend: Box<dyn InputBackend>) -> Self {
        let stop = Arc::new(AtomicBool::new(false));
        let running = Arc::new(AtomicBool::new(true));
        let count = Arc::new(AtomicU64::new(0));

        let stop_flag = Arc::clone(&stop);
        let running_flag = Arc::clone(&running);
        let count_flag = Arc::clone(&count);

        let handle = thread::Builder::new()
            .name("qingdian-clicker".into())
            .spawn(move || {
                let rng = RefCell::new(Rng::seed());
                let mut clicks: u64 = 0;
                let mut alternate_right = false;

                let mut do_click = |backend: &dyn InputBackend, clicks: &mut u64| -> bool {
                    let (mut x, mut y) = match config.position {
                        ClickPosition::Current => backend.cursor(),
                        ClickPosition::Fixed { x, y } => (x, y),
                    };
                    if config.jitter_px > 0 {
                        x += rng.borrow_mut().range(-config.jitter_px, config.jitter_px);
                        y += rng.borrow_mut().range(-config.jitter_px, config.jitter_px);
                    }
                    let button = if config.mode == ClickMode::Alternate {
                        alternate_right = !alternate_right;
                        if alternate_right {
                            MouseButton::Right
                        } else {
                            MouseButton::Left
                        }
                    } else {
                        config.button
                    };

                    if config.mode == ClickMode::Hold {
                        if backend.button_down(button).is_err() {
                            return false;
                        }
                        sleep_checked(stop_flag.as_ref(), config.hold_ms);
                        if backend.button_up(button).is_err() {
                            return false;
                        }
                    } else if backend.click(x, y, button).is_err() {
                        return false;
                    }

                    *clicks += 1;
                    count_flag.store(*clicks, Ordering::Relaxed);
                    if config.beep {
                        backend.beep(config.beep_kind);
                    }
                    true
                };

                while !stop_flag.load(Ordering::Relaxed) {
                    match config.mode {
                        ClickMode::Single | ClickMode::Hold | ClickMode::Alternate => {
                            if !do_click(backend.as_ref(), &mut clicks) {
                                break;
                            }
                        }
                        ClickMode::Double => {
                            if !do_click(backend.as_ref(), &mut clicks) {
                                break;
                            }
                            sleep_checked(stop_flag.as_ref(), config.double_gap_ms);
                            if !do_click(backend.as_ref(), &mut clicks) {
                                break;
                            }
                        }
                        ClickMode::Burst => {
                            for _ in 0..config.burst_count.max(1) {
                                if stop_flag.load(Ordering::Relaxed) {
                                    break;
                                }
                                if !do_click(backend.as_ref(), &mut clicks) {
                                    break;
                                }
                                sleep_checked(stop_flag.as_ref(), config.interval_ms);
                            }
                            sleep_checked(stop_flag.as_ref(), config.burst_pause_ms);
                        }
                    }

                    if config.limit > 0 && clicks >= config.limit {
                        break;
                    }
                    let jitter = if config.jitter_ms > 0 {
                        rng.borrow_mut().range(0, config.jitter_ms as i32) as u64
                    } else {
                        0
                    };
                    sleep_checked(stop_flag.as_ref(), config.interval_ms + jitter);
                }

                let _ = backend.release_all();
                running_flag.store(false, Ordering::Relaxed);
            })
            .ok();

        Self {
            stop,
            running,
            count,
            handle,
        }
    }

    pub fn stop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        if let Some(handle) = self.handle.take() {
            let _ = handle.join();
        }
        self.running.store(false, Ordering::Relaxed);
    }

    pub fn snapshot(&self) -> ClickSnapshot {
        ClickSnapshot {
            running: self.running.load(Ordering::Relaxed),
            count: self.count.load(Ordering::Relaxed),
        }
    }
}

impl Drop for ClickEngine {
    fn drop(&mut self) {
        self.stop();
    }
}

fn sleep_checked(stop: &AtomicBool, millis: u64) {
    let mut remaining = millis;
    while remaining > 0 && !stop.load(Ordering::Relaxed) {
        let slice = remaining.min(20);
        thread::sleep(Duration::from_millis(slice));
        remaining -= slice;
    }
}

struct Rng(u64);

impl Rng {
    fn seed() -> Self {
        let nanos = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x9E37_79B9_7F4A_7C15);
        Self(nanos | 1)
    }

    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn range(&mut self, min: i32, max: i32) -> i32 {
        if max <= min {
            return min;
        }
        let span = (max - min + 1) as u64;
        min + (self.next() % span) as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicU64;

    struct FakeBackend {
        clicks: Arc<AtomicU64>,
    }

    impl FakeBackend {
        fn new() -> (Self, Arc<AtomicU64>) {
            let counter = Arc::new(AtomicU64::new(0));
            (
                Self {
                    clicks: Arc::clone(&counter),
                },
                counter,
            )
        }
    }

    impl InputBackend for FakeBackend {
        fn click(&self, _x: i32, _y: i32, _button: MouseButton) -> Result<(), String> {
            self.clicks.fetch_add(1, Ordering::Relaxed);
            Ok(())
        }
        fn move_to(&self, _x: i32, _y: i32) -> Result<(), String> {
            Ok(())
        }
        fn key(&self, _virtual_key: u32, _modifiers: u32) -> Result<(), String> {
            Ok(())
        }
        fn scroll(&self, _up: bool, _notches: i32) -> Result<(), String> {
            Ok(())
        }
        fn cursor(&self) -> (i32, i32) {
            (0, 0)
        }
        fn button_down(&self, _button: MouseButton) -> Result<(), String> {
            Ok(())
        }
        fn button_up(&self, _button: MouseButton) -> Result<(), String> {
            Ok(())
        }
        fn release_all(&self) -> Result<(), String> {
            Ok(())
        }
    }

    #[test]
    fn stops_at_limit() {
        let (backend, counter) = FakeBackend::new();
        let config = ClickConfig {
            interval_ms: 5,
            limit: 5,
            ..ClickConfig::default()
        };
        let mut engine = ClickEngine::start(config, Box::new(backend));
        for _ in 0..200 {
            if !engine.snapshot().running {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let snapshot = engine.snapshot();
        engine.stop();
        assert!(!snapshot.running, "应在到达上限后停止");
        assert_eq!(counter.load(Ordering::Relaxed), 5);
    }

    #[test]
    fn stop_releases_quickly() {
        let (backend, _) = FakeBackend::new();
        let config = ClickConfig {
            interval_ms: 50,
            limit: 0,
            ..ClickConfig::default()
        };
        let mut engine = ClickEngine::start(config, Box::new(backend));
        thread::sleep(Duration::from_millis(30));
        engine.stop();
        assert!(!engine.snapshot().running);
    }

    #[test]
    fn burst_mode_counts() {
        let (backend, counter) = FakeBackend::new();
        let config = ClickConfig {
            mode: ClickMode::Burst,
            burst_count: 3,
            burst_pause_ms: 5,
            interval_ms: 1,
            limit: 3,
            ..ClickConfig::default()
        };
        let mut engine = ClickEngine::start(config, Box::new(backend));
        for _ in 0..200 {
            if !engine.snapshot().running {
                break;
            }
            thread::sleep(Duration::from_millis(10));
        }
        engine.stop();
        assert_eq!(counter.load(Ordering::Relaxed), 3);
    }
}



