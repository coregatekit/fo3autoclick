use std::sync::{Arc, Mutex, mpsc};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::alert;
use crate::capture::{self, WindowInfo};
use crate::config::{BotConfig, InputMode};
use crate::detector::{GameState, classify_frame};
use crate::engine::{BotAction, BotEngine, CaptureOutcome};

const MAX_LOG_ENTRIES: usize = 100;
const ALERT_DIALOG_TITLE: &str = "FO3 League Autoclick - แจ้งเตือน";

fn should_probe_window(last_probe: Option<Instant>, now: Instant, interval: Duration) -> bool {
    match last_probe {
        None => true,
        Some(prev) => now.saturating_duration_since(prev) >= interval,
    }
}

pub trait GameBackend: Send + 'static {
    fn find_window(&self, title: &str) -> Option<WindowInfo>;
    fn capture(&self, hwnd: isize) -> CaptureOutcome;
    fn click(&self, hwnd: isize, x: i32, y: i32, mode: InputMode) -> Result<(), String>;
    fn notify_alert(&self, title: &str, message: &str, popup: bool, sound: bool);
}

pub struct Win32Backend;

impl GameBackend for Win32Backend {
    fn find_window(&self, title: &str) -> Option<WindowInfo> {
        capture::find_game_window(title)
    }

    fn capture(&self, hwnd: isize) -> CaptureOutcome {
        capture::capture_client_frame(hwnd)
    }

    fn click(&self, hwnd: isize, x: i32, y: i32, mode: InputMode) -> Result<(), String> {
        crate::input::send_click(hwnd, x, y, mode)
    }

    fn notify_alert(&self, title: &str, message: &str, popup: bool, sound: bool) {
        alert::trigger_alert(title, message, popup, sound);
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RunStatus {
    Stopped,
    Running,
    Paused,
    Alerted,
}

#[derive(Debug, Clone)]
pub struct BotSnapshot {
    pub status: RunStatus,
    pub window_found: bool,
    pub window_minimized: bool,
    pub window_title_actual: String,
    pub window_size: (u32, u32),
    pub current_state: GameState,
    pub matches_completed: u32,
    pub elapsed_secs: u64,
    pub active_alert: Option<String>,
    pub logs: Vec<String>,
}

impl Default for BotSnapshot {
    fn default() -> Self {
        Self {
            status: RunStatus::Stopped,
            window_found: false,
            window_minimized: false,
            window_title_actual: String::new(),
            window_size: (0, 0),
            current_state: GameState::Unknown,
            matches_completed: 0,
            elapsed_secs: 0,
            active_alert: None,
            logs: Vec::new(),
        }
    }
}

#[derive(Debug, Clone)]
pub enum WorkerCommand {
    Start,
    Pause,
    Stop,
    UpdateConfig(BotConfig),
    DismissAlert,
    TestCapture,
    TestClick,
    Shutdown,
}

pub struct BotHandle {
    tx: mpsc::Sender<WorkerCommand>,
    snapshot: Arc<Mutex<BotSnapshot>>,
    join: Option<JoinHandle<()>>,
}

impl BotHandle {
    pub fn spawn_with_backend<B: GameBackend>(config: BotConfig, backend: B) -> Self {
        let (tx, rx) = mpsc::channel();
        let snapshot = Arc::new(Mutex::new(BotSnapshot::default()));
        let worker_snapshot = Arc::clone(&snapshot);
        let initial_config = config.sanitized();

        let join = thread::spawn(move || {
            let mut worker = WorkerLoop::new(initial_config, backend, worker_snapshot);
            worker.run(rx);
        });

        Self {
            tx,
            snapshot,
            join: Some(join),
        }
    }

    pub fn spawn_win32(config: BotConfig) -> Self {
        Self::spawn_with_backend(config, Win32Backend)
    }

    pub fn send(&self, cmd: WorkerCommand) {
        let _ = self.tx.send(cmd);
    }

    pub fn snapshot(&self) -> BotSnapshot {
        self.snapshot
            .lock()
            .map(|s| s.clone())
            .unwrap_or_default()
    }
}

impl Drop for BotHandle {
    fn drop(&mut self) {
        let _ = self.tx.send(WorkerCommand::Shutdown);
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
    }
}

struct WorkerLoop<B: GameBackend> {
    config: BotConfig,
    backend: B,
    engine: BotEngine,
    snapshot: Arc<Mutex<BotSnapshot>>,
    status: RunStatus,
    accumulated_run_secs: u64,
    run_started_at: Option<Instant>,
    last_window_probe: Option<Instant>,
    next_poll_at: Instant,
}

impl<B: GameBackend> WorkerLoop<B> {
    fn new(config: BotConfig, backend: B, snapshot: Arc<Mutex<BotSnapshot>>) -> Self {
        let now = Instant::now();
        Self {
            engine: BotEngine::new(config.clone()),
            config,
            backend,
            snapshot,
            status: RunStatus::Stopped,
            accumulated_run_secs: 0,
            run_started_at: None,
            last_window_probe: None,
            next_poll_at: now,
        }
    }

    fn current_elapsed_secs(&self, now: Instant) -> u64 {
        let running = self
            .run_started_at
            .map(|start| now.saturating_duration_since(start).as_secs())
            .unwrap_or(0);
        self.accumulated_run_secs + running
    }

    fn pause_timer(&mut self, now: Instant) {
        if let Some(start) = self.run_started_at.take() {
            self.accumulated_run_secs += now.saturating_duration_since(start).as_secs();
        }
    }

    fn update_snapshot<F: FnOnce(&mut BotSnapshot)>(&self, f: F) {
        if let Ok(mut snap) = self.snapshot.lock() {
            f(&mut snap);
        }
    }

    fn push_log(&self, msg: String) {
        let elapsed = self.current_elapsed_secs(Instant::now());
        let h = elapsed / 3600;
        let m = (elapsed % 3600) / 60;
        let s = elapsed % 60;
        let line = format!("[{h:02}:{m:02}:{s:02}] {msg}");
        self.update_snapshot(|snap| {
            snap.logs.push(line);
            if snap.logs.len() > MAX_LOG_ENTRIES {
                let overflow = snap.logs.len() - MAX_LOG_ENTRIES;
                snap.logs.drain(0..overflow);
            }
        });
    }

    fn sync_window_info(&self, win: Option<&WindowInfo>) {
        self.update_snapshot(|snap| match win {
            Some(info) => {
                snap.window_found = true;
                snap.window_minimized = info.minimized;
                snap.window_title_actual = info.title.clone();
                snap.window_size = (info.width, info.height);
            }
            None => {
                snap.window_found = false;
                snap.window_minimized = false;
                snap.window_title_actual.clear();
                snap.window_size = (0, 0);
            }
        });
    }

    fn run(&mut self, rx: mpsc::Receiver<WorkerCommand>) {
        loop {
            let now = Instant::now();
            let timeout = if self.status == RunStatus::Running {
                self.next_poll_at.saturating_duration_since(now)
            } else {
                Duration::from_millis(250)
            };

            match rx.recv_timeout(timeout) {
                Ok(cmd) => {
                    if !self.handle_command(cmd) {
                        break;
                    }
                    // Drain any queued commands before polling.
                    while let Ok(next_cmd) = rx.try_recv() {
                        if !self.handle_command(next_cmd) {
                            return;
                        }
                    }
                }
                Err(mpsc::RecvTimeoutError::Timeout) => {}
                Err(mpsc::RecvTimeoutError::Disconnected) => break,
            }

            let now = Instant::now();
            if self.status == RunStatus::Running {
                if now >= self.next_poll_at {
                    self.run_bot_tick(now);
                    self.next_poll_at =
                        Instant::now() + Duration::from_millis(self.config.poll_interval_ms);
                }
            } else if should_probe_window(self.last_window_probe, now, Duration::from_secs(1)) {
                let win = self.backend.find_window(&self.config.window_title);
                self.sync_window_info(win.as_ref());
                self.last_window_probe = Some(now);
            }
        }
    }

    fn handle_command(&mut self, cmd: WorkerCommand) -> bool {
        let now = Instant::now();
        match cmd {
            WorkerCommand::Start => {
                if self.status == RunStatus::Stopped {
                    self.engine.reset();
                    self.accumulated_run_secs = 0;
                } else {
                    self.engine.clear_transient_timers();
                }
                self.status = RunStatus::Running;
                self.run_started_at = Some(now);
                self.next_poll_at = now;
                self.update_snapshot(|snap| {
                    snap.status = RunStatus::Running;
                    snap.active_alert = None;
                    snap.matches_completed = self.engine.matches_completed();
                    snap.elapsed_secs = self.current_elapsed_secs(now);
                });
                self.push_log("เริ่มการทำงานอัตโนมัติ".to_string());
            }
            WorkerCommand::Pause => {
                self.pause_timer(now);
                if self.status == RunStatus::Running {
                    self.status = RunStatus::Paused;
                    self.update_snapshot(|snap| {
                        snap.status = RunStatus::Paused;
                        snap.elapsed_secs = self.current_elapsed_secs(now);
                    });
                    self.push_log("หยุดชั่วคราว".to_string());
                }
            }
            WorkerCommand::Stop => {
                self.pause_timer(now);
                self.status = RunStatus::Stopped;
                self.engine.reset();
                self.accumulated_run_secs = 0;
                self.update_snapshot(|snap| {
                    snap.status = RunStatus::Stopped;
                    snap.active_alert = None;
                    snap.matches_completed = 0;
                    snap.elapsed_secs = 0;
                });
                self.push_log("หยุดการทำงานและรีเซ็ตตัวนับ".to_string());
            }
            WorkerCommand::UpdateConfig(new_cfg) => {
                let sanitized = new_cfg.sanitized();
                if sanitized != self.config {
                    let mode_label = match sanitized.input_mode {
                        InputMode::BackgroundPostMessage => "PostMessage",
                        InputMode::ForegroundSendInput => "SendInput",
                    };
                    self.config = sanitized;
                    self.engine.update_config(self.config.clone());
                    self.push_log(format!(
                        "อัปเดตการตั้งค่า: mode={mode_label}, poll={}ms, cooldown={}ms, unknown={}s, black={}s, auto_renew={}",
                        self.config.poll_interval_ms,
                        self.config.click_cooldown_ms,
                        self.config.unknown_timeout_secs,
                        self.config.black_screen_timeout_secs,
                        self.config.auto_renew_contract
                    ));
                }
            }
            WorkerCommand::DismissAlert => {
                if self.status == RunStatus::Alerted {
                    self.status = RunStatus::Paused;
                }
                self.engine.clear_transient_timers();
                self.update_snapshot(|snap| {
                    snap.active_alert = None;
                    if snap.status == RunStatus::Alerted {
                        snap.status = RunStatus::Paused;
                    }
                });
                self.push_log("รับทราบการแจ้งเตือนแล้ว (สถานะ: หยุดชั่วคราว)".to_string());
            }
            WorkerCommand::TestCapture => {
                self.run_diagnostic_capture();
            }
            WorkerCommand::TestClick => {
                self.run_diagnostic_click();
            }
            WorkerCommand::Shutdown => {
                return false;
            }
        }
        true
    }

    fn run_bot_tick(&mut self, now: Instant) {
        let win = self.backend.find_window(&self.config.window_title);
        self.sync_window_info(win.as_ref());
        self.last_window_probe = Some(now);

        let outcome = match &win {
            None => CaptureOutcome::WindowNotFound,
            Some(info) if info.minimized => CaptureOutcome::WindowMinimized,
            Some(info) => self.backend.capture(info.hwnd),
        };

        let frame_dims = match &outcome {
            CaptureOutcome::Frame(f) => Some((f.width, f.height)),
            _ => None,
        };

        let step = self.engine.step(outcome, now);
        let elapsed = self.current_elapsed_secs(now);

        self.update_snapshot(|snap| {
            snap.current_state = step.state;
            snap.matches_completed = self.engine.matches_completed();
            snap.elapsed_secs = elapsed;
        });

        if let Some(reason) = step.alert {
            if let Some(log_msg) = step.log {
                self.push_log(log_msg);
            }
            let msg = reason.message_th();
            self.pause_timer(now);
            self.status = RunStatus::Alerted;
            self.update_snapshot(|snap| {
                snap.status = RunStatus::Alerted;
                snap.active_alert = Some(msg.clone());
                snap.elapsed_secs = self.current_elapsed_secs(now);
            });
            self.backend.notify_alert(
                ALERT_DIALOG_TITLE,
                &msg,
                self.config.popup_alert_enabled,
                self.config.sound_enabled,
            );
            return;
        }

        if let BotAction::Click(target) = step.action {
            if let Some(info) = &win {
                let (w, h) = if info.width > 0 && info.height > 0 {
                    (info.width, info.height)
                } else {
                    frame_dims.unwrap_or((1920, 1080))
                };
                let (cx, cy) = target.to_client_coords(w, h);
                let mode_label = match self.config.input_mode {
                    InputMode::BackgroundPostMessage => "PostMessage",
                    InputMode::ForegroundSendInput => "SendInput",
                };
                let base_log = step
                    .log
                    .unwrap_or_else(|| format!("คลิก {}", step.state.label_th()));
                self.push_log(format!(
                    "{base_log} @ ({cx}, {cy}) [{w}x{h}, {mode_label}]"
                ));
                if let Err(err) = self.backend.click(info.hwnd, cx, cy, self.config.input_mode) {
                    self.push_log(format!("ส่งคำสั่งคลิกไม่สำเร็จ ({cx}, {cy}): {err}"));
                }
            } else if let Some(log_msg) = step.log {
                self.push_log(log_msg);
            }
        } else if let Some(log_msg) = step.log {
            self.push_log(log_msg);
        }
    }

    fn run_diagnostic_capture(&mut self) {
        let win = self.backend.find_window(&self.config.window_title);
        self.sync_window_info(win.as_ref());
        let Some(info) = win else {
            self.push_log("ทดสอบจับภาพ: ไม่พบหน้าต่างเกม".to_string());
            return;
        };
        if info.minimized {
            self.push_log("ทดสอบจับภาพ: หน้าต่างเกมถูกพับอยู่ (Minimized)".to_string());
            return;
        }
        match self.backend.capture(info.hwnd) {
            CaptureOutcome::Frame(frame) => {
                let det = classify_frame(&frame);
                self.update_snapshot(|snap| {
                    snap.current_state = det.state;
                });
                let target_note = det
                    .click_target
                    .map(|t| {
                        let (cx, cy) = t.to_client_coords(frame.width, frame.height);
                        format!(" | เป้าคลิก ({cx}, {cy})")
                    })
                    .unwrap_or_default();
                self.push_log(format!(
                    "ทดสอบจับภาพสำเร็จ ({}x{}): {}{}",
                    frame.width,
                    frame.height,
                    det.state.label_th(),
                    target_note
                ));
            }
            CaptureOutcome::BlackFrame => {
                self.update_snapshot(|snap| {
                    snap.current_state = GameState::Unknown;
                });
                self.push_log("ทดสอบจับภาพ: หน้าจอเป็นสีดำสนิท (อาจกำลังโหลด)".to_string());
            }
            CaptureOutcome::WindowMinimized => {
                self.push_log("ทดสอบจับภาพ: หน้าต่างเกมถูกพับอยู่".to_string());
            }
            CaptureOutcome::WindowNotFound => {
                self.push_log("ทดสอบจับภาพ: ไม่พบหน้าต่างเกม".to_string());
            }
            CaptureOutcome::CaptureFailed(err) => {
                self.push_log(format!("ทดสอบจับภาพล้มเหลว: {err}"));
            }
        }
    }

    fn run_diagnostic_click(&mut self) {
        let win = self.backend.find_window(&self.config.window_title);
        self.sync_window_info(win.as_ref());
        let Some(info) = win else {
            self.push_log("ทดสอบคลิก: ไม่พบหน้าต่างเกม".to_string());
            return;
        };
        if info.minimized {
            self.push_log("ทดสอบคลิก: หน้าต่างเกมถูกพับอยู่ ไม่สามารถคลิกได้".to_string());
            return;
        }
        match self.backend.capture(info.hwnd) {
            CaptureOutcome::Frame(frame) => {
                let det = classify_frame(&frame);
                self.update_snapshot(|snap| {
                    snap.current_state = det.state;
                });
                if let Some(target) = det.click_target {
                    let (w, h) = if info.width > 0 && info.height > 0 {
                        (info.width, info.height)
                    } else {
                        (frame.width, frame.height)
                    };
                    let (cx, cy) = target.to_client_coords(w, h);
                    match self.backend.click(info.hwnd, cx, cy, self.config.input_mode) {
                        Ok(()) => self.push_log(format!(
                            "ทดสอบคลิกสำเร็จที่ ({cx}, {cy}) บนสถานะ '{}'",
                            det.state.label_th()
                        )),
                        Err(err) => self.push_log(format!("ทดสอบคลิกล้มเหลว: {err}")),
                    }
                } else {
                    self.push_log(format!(
                        "ทดสอบคลิก: หน้าจอ '{}' ไม่มีปุ่มที่ต้องคลิก (จะไม่คลิกมั่ว)",
                        det.state.label_th()
                    ));
                }
            }
            CaptureOutcome::BlackFrame => {
                self.push_log("ทดสอบคลิก: หน้าจอเป็นสีดำสนิท (อาจกำลังโหลด) จะไม่คลิก".to_string());
            }
            CaptureOutcome::CaptureFailed(err) => {
                self.push_log(format!("ทดสอบคลิก: จับภาพไม่ได้ ({err})"));
            }
            CaptureOutcome::WindowMinimized => {
                self.push_log("ทดสอบคลิก: หน้าต่างเกมถูกพับอยู่".to_string());
            }
            CaptureOutcome::WindowNotFound => {
                self.push_log("ทดสอบคลิก: ไม่พบหน้าต่างเกม".to_string());
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::detector::RgbaFrame;

    struct FakeShared {
        window: Option<WindowInfo>,
        outcome: CaptureOutcome,
        clicks: Vec<(i32, i32, InputMode)>,
        alerts: Vec<(String, String, bool, bool)>,
    }

    #[derive(Clone)]
    struct FakeBackend {
        shared: Arc<Mutex<FakeShared>>,
    }

    impl FakeBackend {
        fn new(window: Option<WindowInfo>, outcome: CaptureOutcome) -> Self {
            Self {
                shared: Arc::new(Mutex::new(FakeShared {
                    window,
                    outcome,
                    clicks: Vec::new(),
                    alerts: Vec::new(),
                })),
            }
        }
    }

    impl GameBackend for FakeBackend {
        fn find_window(&self, _title: &str) -> Option<WindowInfo> {
            self.shared.lock().unwrap().window.clone()
        }

        fn capture(&self, _hwnd: isize) -> CaptureOutcome {
            self.shared.lock().unwrap().outcome.clone()
        }

        fn click(&self, _hwnd: isize, x: i32, y: i32, mode: InputMode) -> Result<(), String> {
            self.shared.lock().unwrap().clicks.push((x, y, mode));
            Ok(())
        }

        fn notify_alert(&self, title: &str, message: &str, popup: bool, sound: bool) {
            self.shared
                .lock()
                .unwrap()
                .alerts
                .push((title.to_string(), message.to_string(), popup, sound));
        }
    }

    fn make_league_hub_frame() -> RgbaFrame {
        let w = 320u32;
        let h = 180u32;
        let mut data = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..(w * h) {
            data.extend_from_slice(&[25, 28, 34, 255]);
        }
        let mut f = RgbaFrame::new(w, h, data);
        let fill = |f: &mut RgbaFrame, x0: f32, y0: f32, x1: f32, y1: f32, rgba: [u8; 4]| {
            let px0 = (x0 * f.width as f32).floor() as u32;
            let py0 = (y0 * f.height as f32).floor() as u32;
            let px1 = (x1 * f.width as f32).ceil().min(f.width as f32) as u32;
            let py1 = (y1 * f.height as f32).ceil().min(f.height as f32) as u32;
            for y in py0..py1 {
                for x in px0..px1 {
                    let idx = ((y * f.width + x) * 4) as usize;
                    f.data[idx..idx + 4].copy_from_slice(&rgba);
                }
            }
        };
        fill(&mut f, 0.695, 0.872, 0.829, 0.915, [235, 200, 30, 255]);
        fill(&mut f, 0.580, 0.872, 0.692, 0.915, [225, 225, 225, 255]);
        f
    }

    fn fake_window() -> WindowInfo {
        WindowInfo {
            hwnd: 12345,
            title: "Project FIFA ONLINE 3 TH".to_string(),
            width: 1920,
            height: 1080,
            minimized: false,
        }
    }

    fn wait_until<F: Fn() -> bool>(timeout: Duration, cond: F) -> bool {
        let start = Instant::now();
        while start.elapsed() < timeout {
            if cond() {
                return true;
            }
            thread::sleep(Duration::from_millis(15));
        }
        cond()
    }

    #[test]
    fn worker_clicks_detected_button_when_running() {
        let backend = FakeBackend::new(
            Some(fake_window()),
            CaptureOutcome::Frame(make_league_hub_frame()),
        );
        let shared = backend.shared.clone();
        let cfg = BotConfig {
            poll_interval_ms: 100,
            click_cooldown_ms: 300,
            ..BotConfig::default()
        };

        let handle = BotHandle::spawn_with_backend(cfg, backend);
        handle.send(WorkerCommand::Start);

        let clicked = wait_until(Duration::from_secs(2), || {
            !shared.lock().unwrap().clicks.is_empty()
        });
        assert!(clicked, "worker should have clicked LeagueHub button");

        let (x, y, mode) = shared.lock().unwrap().clicks[0];
        assert!((1120..=1320).contains(&x) && (945..=985).contains(&y));
        assert_eq!(mode, InputMode::BackgroundPostMessage);
        assert_eq!(handle.snapshot().current_state, GameState::LeagueHub);
    }

    #[test]
    fn worker_pauses_and_notifies_on_alert_then_resumes_after_dismiss() {
        let backend = FakeBackend::new(Some(fake_window()), CaptureOutcome::WindowMinimized);
        let shared = backend.shared.clone();
        let cfg = BotConfig {
            poll_interval_ms: 100,
            popup_alert_enabled: true,
            sound_enabled: true,
            ..BotConfig::default()
        };

        let handle = BotHandle::spawn_with_backend(cfg, backend);
        handle.send(WorkerCommand::Start);

        let alerted = wait_until(Duration::from_secs(2), || {
            handle.snapshot().status == RunStatus::Alerted
        });
        assert!(alerted, "worker should enter Alerted state when minimized");
        assert!(handle.snapshot().active_alert.is_some());
        assert_eq!(shared.lock().unwrap().alerts.len(), 1);

        // Fix the frame, dismiss alert, and resume
        shared.lock().unwrap().outcome = CaptureOutcome::Frame(make_league_hub_frame());
        handle.send(WorkerCommand::DismissAlert);
        let paused = wait_until(Duration::from_secs(2), || {
            handle.snapshot().status == RunStatus::Paused && handle.snapshot().active_alert.is_none()
        });
        assert!(paused, "DismissAlert should clear alert and move to Paused");

        handle.send(WorkerCommand::Start);
        let clicked = wait_until(Duration::from_secs(2), || {
            !shared.lock().unwrap().clicks.is_empty()
        });
        assert!(clicked, "worker should resume clicking after Start");
    }

    #[test]
    fn worker_test_capture_updates_state_without_clicking() {
        let backend = FakeBackend::new(
            Some(fake_window()),
            CaptureOutcome::Frame(make_league_hub_frame()),
        );
        let shared = backend.shared.clone();
        let handle = BotHandle::spawn_with_backend(BotConfig::default(), backend);

        handle.send(WorkerCommand::TestCapture);
        let detected = wait_until(Duration::from_secs(2), || {
            handle.snapshot().current_state == GameState::LeagueHub
        });
        assert!(detected, "TestCapture should detect LeagueHub state");
        assert!(
            shared.lock().unwrap().clicks.is_empty(),
            "TestCapture must never send clicks"
        );
        assert_eq!(handle.snapshot().status, RunStatus::Stopped);
    }

    #[test]
    fn should_probe_window_probes_immediately_when_never_probed() {
        let now = Instant::now();
        assert!(should_probe_window(None, now, Duration::from_secs(1)));
        assert!(!should_probe_window(Some(now), now, Duration::from_secs(1)));
        assert!(should_probe_window(
            Some(now),
            now + Duration::from_secs(1),
            Duration::from_secs(1),
        ));
    }

    #[test]
    fn worker_skips_duplicate_update_config_log_and_logs_click_coordinates() {
        let backend = FakeBackend::new(
            Some(fake_window()),
            CaptureOutcome::Frame(make_league_hub_frame()),
        );
        let cfg = BotConfig {
            poll_interval_ms: 100,
            click_cooldown_ms: 300,
            ..BotConfig::default()
        };
        let handle = BotHandle::spawn_with_backend(cfg.clone(), backend);

        // Sending unchanged config twice should NOT spam "อัปเดตการตั้งค่า"
        handle.send(WorkerCommand::UpdateConfig(cfg.clone()));
        handle.send(WorkerCommand::UpdateConfig(cfg.clone()));

        // Sending a changed config SHOULD log once with timeout details
        let mut changed_cfg = cfg;
        changed_cfg.black_screen_timeout_secs = 45;
        handle.send(WorkerCommand::UpdateConfig(changed_cfg));
        handle.send(WorkerCommand::Start);

        let done = wait_until(Duration::from_secs(2), || {
            handle
                .snapshot()
                .logs
                .iter()
                .any(|l| l.contains("1221") && l.contains("966"))
        });
        let logs = handle.snapshot().logs;
        let update_logs = logs
            .iter()
            .filter(|l| l.contains("อัปเดตการตั้งค่า"))
            .count();
        assert_eq!(
            update_logs, 1,
            "unchanged UpdateConfig must not spam logs, got logs: {logs:?}"
        );
        assert!(
            done,
            "click log should include client coordinates (1221, 966), got logs: {logs:?}"
        );
    }
}
