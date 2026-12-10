use std::time::{Duration, Instant};

use crate::config::BotConfig;
use crate::detector::{classify_frame, ClickTarget, GameState, RgbaFrame};

#[derive(Debug, Clone)]
pub enum CaptureOutcome {
    Frame(RgbaFrame),
    BlackFrame,
    WindowNotFound,
    WindowMinimized,
    CaptureFailed(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AlertReason {
    WindowNotFound,
    WindowMinimized,
    CaptureFailed(String),
    BlackScreenTimeout,
    UnknownScreenTimeout,
    SimulationTimeout,
    StuckState { state: GameState, clicks: u32 },
    MaxMatchesReached(u32),
    ContractRenewalRequired,
}

impl AlertReason {
    pub fn message_th(&self) -> String {
        match self {
            AlertReason::WindowNotFound => {
                "ไม่พบหน้าต่างเกม FIFA Online 3 กรุณาเปิดเกมและตรวจสอบชื่อหน้าต่าง".to_string()
            }
            AlertReason::WindowMinimized => {
                "หน้าต่างเกมถูกพับ (Minimized) อยู่ ทำให้จับภาพหน้าจอไม่ได้ กรุณาเปิดหน้าต่างเกมไว้ด้านหลังโปรแกรมอื่นแทนการพับ".to_string()
            }
            AlertReason::CaptureFailed(err) => {
                format!("ไม่สามารถจับภาพหน้าจอเกมได้: {err}")
            }
            AlertReason::BlackScreenTimeout => {
                "หน้าจอเกมเป็นสีดำสนิทนานเกินกำหนด (อาจเกมค้าง โหลดไม่ขึ้น หรือไม่ได้อยู่ในโหมด Windowed)".to_string()
            }
            AlertReason::UnknownScreenTimeout => {
                "พบหน้าจอที่ไม่รู้จักนานเกินกำหนด (อาจจบฤดูกาล / นักเตะหมดสัญญา / มีป๊อปอัปแจ้งเตือน) กรุณาตรวจสอบเกม".to_string()
            }
            AlertReason::SimulationTimeout => {
                "การจำลองการแข่งขันใช้เวลานานผิดปกติ กรุณาตรวจสอบหน้าจอเกม".to_string()
            }
            AlertReason::StuckState { state, clicks } => {
                format!(
                    "บอทคลิกหน้าจอ '{}' ซ้ำ {} ครั้งแล้วแต่หน้าจอไม่เปลี่ยน (อาจตั๋วจำลองหมด หรือเกมไม่รับคลิกพื้นหลัง)",
                    state.label_th(),
                    clicks
                )
            }
            AlertReason::MaxMatchesReached(count) => {
                format!("จำลองครบตามจำนวนที่ตั้งไว้แล้ว ({count} นัด)")
            }
            AlertReason::ContractRenewalRequired => {
                "พบหน้าต่างต่อสัญญาสตาฟ/นักเตะ กรุณาตรวจสอบและกดต่อสัญญา (หรือเปิด 'ต่อสัญญาอัตโนมัติ' ในการตั้งค่า)".to_string()
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum BotAction {
    None,
    Click(ClickTarget),
}

#[derive(Debug, Clone, PartialEq)]
pub struct EngineStep {
    pub state: GameState,
    pub action: BotAction,
    pub alert: Option<AlertReason>,
    pub log: Option<String>,
}

const MAX_NOTICE_CLICKS_WITHOUT_PROGRESS: u32 = 3;

pub struct BotEngine {
    config: BotConfig,
    last_state: GameState,
    last_click_state: Option<GameState>,
    last_click_at: Option<Instant>,
    same_state_clicks: u32,
    notice_clicks_without_progress: u32,
    unknown_since: Option<Instant>,
    black_since: Option<Instant>,
    simulating_since: Option<Instant>,
    match_in_progress: bool,
    matches_completed: u32,
}

impl BotEngine {
    pub fn new(config: BotConfig) -> Self {
        Self {
            config: config.sanitized(),
            last_state: GameState::Unknown,
            last_click_state: None,
            last_click_at: None,
            same_state_clicks: 0,
            notice_clicks_without_progress: 0,
            unknown_since: None,
            black_since: None,
            simulating_since: None,
            match_in_progress: false,
            matches_completed: 0,
        }
    }

    pub fn update_config(&mut self, config: BotConfig) {
        self.config = config.sanitized();
    }

    pub fn reset(&mut self) {
        self.last_state = GameState::Unknown;
        self.match_in_progress = false;
        self.matches_completed = 0;
        self.clear_transient_timers();
    }

    pub fn clear_transient_timers(&mut self) {
        self.last_click_state = None;
        self.last_click_at = None;
        self.same_state_clicks = 0;
        self.notice_clicks_without_progress = 0;
        self.unknown_since = None;
        self.black_since = None;
        self.simulating_since = None;
    }

    pub fn matches_completed(&self) -> u32 {
        self.matches_completed
    }

    pub fn last_state(&self) -> GameState {
        self.last_state
    }

    pub fn step(&mut self, outcome: CaptureOutcome, now: Instant) -> EngineStep {
        match outcome {
            CaptureOutcome::WindowNotFound => {
                return self.emit_alert(self.last_state, AlertReason::WindowNotFound);
            }
            CaptureOutcome::WindowMinimized => {
                return self.emit_alert(self.last_state, AlertReason::WindowMinimized);
            }
            CaptureOutcome::CaptureFailed(msg) => {
                return self.emit_alert(self.last_state, AlertReason::CaptureFailed(msg));
            }
            CaptureOutcome::BlackFrame => self.step_black_frame(now),
            CaptureOutcome::Frame(frame) => {
                if frame.is_valid() && frame.is_all_black() {
                    self.step_black_frame(now)
                } else {
                    let black_wait_secs = self
                        .black_since
                        .take()
                        .map(|since| now.saturating_duration_since(since).as_secs());
                    self.step_frame(&frame, now, black_wait_secs)
                }
            }
        }
    }

    fn emit_alert(&mut self, state: GameState, reason: AlertReason) -> EngineStep {
        let log_msg = format!("แจ้งเตือน: {}", reason.message_th());
        self.clear_transient_timers();
        EngineStep {
            state,
            action: BotAction::None,
            alert: Some(reason),
            log: Some(log_msg),
        }
    }

    fn step_black_frame(&mut self, now: Instant) -> EngineStep {
        self.last_state = GameState::Unknown;
        self.unknown_since = None;
        self.simulating_since = None;

        let entered = self.black_since.is_none();
        let since = *self.black_since.get_or_insert(now);
        let timeout = Duration::from_secs(self.config.black_screen_timeout_secs);
        if now.saturating_duration_since(since) >= timeout {
            return self.emit_alert(GameState::Unknown, AlertReason::BlackScreenTimeout);
        }

        EngineStep {
            state: GameState::Unknown,
            action: BotAction::None,
            alert: None,
            log: if entered {
                Some(format!(
                    "พบหน้าจอดำ (กำลังโหลด) — รอได้สูงสุด {} วินาที",
                    self.config.black_screen_timeout_secs
                ))
            } else {
                None
            },
        }
    }

    fn step_frame(
        &mut self,
        frame: &RgbaFrame,
        now: Instant,
        black_wait_secs: Option<u64>,
    ) -> EngineStep {
        let det = classify_frame(frame);
        let prev_state = self.last_state;
        let state = det.state;
        self.last_state = state;

        let recovery_note = black_wait_secs.map(|secs| {
            format!(
                "หายจากจอดำหลังรอ {} วินาที -> {}",
                secs,
                state.label_th()
            )
        });

        match state {
            GameState::Unknown => {
                self.simulating_since = None;
                let entered = self.unknown_since.is_none();
                let since = *self.unknown_since.get_or_insert(now);
                if now.saturating_duration_since(since)
                    >= Duration::from_secs(self.config.unknown_timeout_secs)
                {
                    return self.emit_alert(state, AlertReason::UnknownScreenTimeout);
                }
                let log = match (recovery_note, entered) {
                    (Some(rec), _) => Some(format!(
                        "{rec} (รอไม่รู้จักหน้าจอสูงสุด {} วินาที)",
                        self.config.unknown_timeout_secs
                    )),
                    (None, true) => Some(format!(
                        "ตรวจพบหน้าจอไม่รู้จัก (ก่อนหน้า: {}) — รอได้สูงสุด {} วินาที",
                        prev_state.label_th(),
                        self.config.unknown_timeout_secs
                    )),
                    (None, false) => None,
                };
                EngineStep {
                    state,
                    action: BotAction::None,
                    alert: None,
                    log,
                }
            }
            GameState::Simulating => {
                self.unknown_since = None;
                self.same_state_clicks = 0;
                self.notice_clicks_without_progress = 0;
                self.last_click_state = None;
                self.match_in_progress = true;

                let entered = self.simulating_since.is_none();
                let since = *self.simulating_since.get_or_insert(now);
                if now.saturating_duration_since(since)
                    >= Duration::from_secs(self.config.sim_timeout_secs)
                {
                    return self.emit_alert(state, AlertReason::SimulationTimeout);
                }
                let log = match (recovery_note, entered) {
                    (Some(rec), _) => Some(rec),
                    (None, true) => Some(format!(
                        "เปลี่ยนสถานะ: {} -> {}",
                        prev_state.label_th(),
                        state.label_th()
                    )),
                    (None, false) => None,
                };
                EngineStep {
                    state,
                    action: BotAction::None,
                    alert: None,
                    log,
                }
            }
            GameState::ContractRenewal if !self.config.auto_renew_contract => {
                self.unknown_since = None;
                self.simulating_since = None;
                self.emit_alert(state, AlertReason::ContractRenewalRequired)
            }
            GameState::LeagueHub
            | GameState::SimReady
            | GameState::PostMatchAction
            | GameState::CupResultAction
            | GameState::ContractRenewal
            | GameState::LevelUpPopup
            | GameState::NoticePopup => {
                self.unknown_since = None;
                self.simulating_since = None;

                let mut completion_note: Option<String> = None;
                if matches!(
                    state,
                    GameState::SimReady | GameState::PostMatchAction | GameState::CupResultAction
                ) {
                    self.match_in_progress = true;
                    self.notice_clicks_without_progress = 0;
                } else if state == GameState::ContractRenewal {
                    self.notice_clicks_without_progress = 0;
                } else if state == GameState::LeagueHub && self.match_in_progress {
                    self.matches_completed += 1;
                    self.match_in_progress = false;
                    self.same_state_clicks = 0;
                    self.last_click_state = None;
                    completion_note = Some(format!("จบการแข่งขันนัดที่ {}", self.matches_completed));
                }

                if state == GameState::LeagueHub
                    && self.config.max_matches > 0
                    && self.matches_completed >= self.config.max_matches
                {
                    return self.emit_alert(
                        state,
                        AlertReason::MaxMatchesReached(self.matches_completed),
                    );
                }

                if self.last_click_state != Some(state) {
                    self.same_state_clicks = 0;
                    self.last_click_state = Some(state);
                }

                let mut prefix_notes: Vec<String> = Vec::new();
                if let Some(rec) = recovery_note {
                    prefix_notes.push(rec);
                }
                if let Some(done) = completion_note {
                    prefix_notes.push(done);
                }
                let prefix = if prefix_notes.is_empty() {
                    None
                } else {
                    Some(prefix_notes.join(" | "))
                };

                if let Some(last_click) = self.last_click_at {
                    if now.saturating_duration_since(last_click)
                        < Duration::from_millis(self.config.click_cooldown_ms)
                    {
                        return EngineStep {
                            state,
                            action: BotAction::None,
                            alert: None,
                            log: prefix,
                        };
                    }
                }

                if state == GameState::NoticePopup
                    && self.notice_clicks_without_progress >= MAX_NOTICE_CLICKS_WITHOUT_PROGRESS
                {
                    return self.emit_alert(
                        state,
                        AlertReason::StuckState {
                            state,
                            clicks: self.notice_clicks_without_progress,
                        },
                    );
                }

                if self.same_state_clicks >= self.config.max_same_state_clicks {
                    return self.emit_alert(
                        state,
                        AlertReason::StuckState {
                            state,
                            clicks: self.same_state_clicks,
                        },
                    );
                }

                if let Some(target) = det.click_target {
                    self.same_state_clicks += 1;
                    if state == GameState::NoticePopup {
                        self.notice_clicks_without_progress += 1;
                    }
                    self.last_click_at = Some(now);
                    let click_text = format!(
                        "คลิก {} (ครั้งที่ {}/{})",
                        state.label_th(),
                        self.same_state_clicks,
                        self.config.max_same_state_clicks
                    );
                    let click_log = match prefix {
                        Some(note) => format!("{note} -> {click_text}"),
                        None => click_text,
                    };
                    EngineStep {
                        state,
                        action: BotAction::Click(target),
                        alert: None,
                        log: Some(click_log),
                    }
                } else {
                    EngineStep {
                        state,
                        action: BotAction::None,
                        alert: None,
                        log: prefix,
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fill_rect(frame: &mut RgbaFrame, x0: f32, y0: f32, x1: f32, y1: f32, rgba: [u8; 4]) {
        let px0 = (x0 * frame.width as f32).floor() as u32;
        let py0 = (y0 * frame.height as f32).floor() as u32;
        let px1 = (x1 * frame.width as f32).ceil().min(frame.width as f32) as u32;
        let py1 = (y1 * frame.height as f32).ceil().min(frame.height as f32) as u32;
        for y in py0..py1 {
            for x in px0..px1 {
                let idx = ((y * frame.width + x) * 4) as usize;
                frame.data[idx..idx + 4].copy_from_slice(&rgba);
            }
        }
    }

    fn make_base_frame() -> RgbaFrame {
        let w = 320u32;
        let h = 180u32;
        let mut data = Vec::with_capacity((w * h * 4) as usize);
        for _ in 0..(w * h) {
            data.extend_from_slice(&[25, 28, 34, 255]);
        }
        RgbaFrame::new(w, h, data)
    }

    fn frame_league_hub() -> RgbaFrame {
        let mut f = make_base_frame();
        fill_rect(&mut f, 0.695, 0.872, 0.829, 0.915, [235, 200, 30, 255]);
        fill_rect(&mut f, 0.580, 0.872, 0.692, 0.915, [225, 225, 225, 255]);
        f
    }

    fn frame_simulating() -> RgbaFrame {
        let mut f = make_base_frame();
        fill_rect(&mut f, 0.250, 0.924, 0.750, 0.930, [145, 120, 40, 255]);
        f
    }

    fn frame_sim_ready() -> RgbaFrame {
        let mut f = make_base_frame();
        fill_rect(&mut f, 0.832, 0.950, 0.850, 0.970, [240, 205, 25, 255]);
        f
    }

    fn frame_post_match() -> RgbaFrame {
        let mut f = make_base_frame();
        fill_rect(&mut f, 0.742, 0.945, 0.845, 0.990, [240, 205, 25, 255]);
        f
    }

    fn frame_unknown() -> RgbaFrame {
        make_base_frame()
    }

    fn frame_cup_result() -> RgbaFrame {
        let mut f = make_base_frame();
        fill_rect(&mut f, 0.816, 0.937, 0.839, 0.974, [240, 205, 25, 255]);
        f
    }

    fn frame_contract_renewal() -> RgbaFrame {
        let mut f = make_base_frame();
        fill_rect(&mut f, 0.434, 0.783, 0.496, 0.813, [225, 225, 225, 255]);
        fill_rect(&mut f, 0.504, 0.783, 0.566, 0.813, [240, 205, 25, 255]);
        f
    }

    fn frame_level_up_popup() -> RgbaFrame {
        let mut f = make_base_frame();
        fill_rect(&mut f, 0.461, 0.280, 0.535, 0.411, [240, 205, 25, 255]);
        fill_rect(&mut f, 0.472, 0.789, 0.527, 0.817, [225, 225, 225, 255]);
        f
    }

    fn frame_notice_popup() -> RgbaFrame {
        let mut f = make_base_frame();
        fill_rect(&mut f, 0.395, 0.369, 0.605, 0.373, [231, 195, 16, 255]);
        fill_rect(&mut f, 0.472, 0.565, 0.527, 0.592, [225, 225, 225, 255]);
        f
    }

    #[test]
    fn clicks_league_hub_and_respects_click_cooldown() {
        let cfg = BotConfig {
            click_cooldown_ms: 1000,
            ..BotConfig::default()
        };
        let mut engine = BotEngine::new(cfg);
        let t0 = Instant::now();

        let step1 = engine.step(CaptureOutcome::Frame(frame_league_hub()), t0);
        assert_eq!(step1.state, GameState::LeagueHub);
        assert!(matches!(step1.action, BotAction::Click(_)));
        assert!(step1.alert.is_none());

        // Within cooldown -> no click
        let step2 = engine.step(
            CaptureOutcome::Frame(frame_league_hub()),
            t0 + Duration::from_millis(500),
        );
        assert_eq!(step2.state, GameState::LeagueHub);
        assert_eq!(step2.action, BotAction::None);
        assert!(step2.alert.is_none());

        // Past cooldown -> clicks again
        let step3 = engine.step(
            CaptureOutcome::Frame(frame_league_hub()),
            t0 + Duration::from_millis(1050),
        );
        assert_eq!(step3.state, GameState::LeagueHub);
        assert!(matches!(step3.action, BotAction::Click(_)));
        assert!(step3.alert.is_none());
    }

    #[test]
    fn waits_during_simulating_and_counts_match_on_return_to_league_hub() {
        let cfg = BotConfig {
            click_cooldown_ms: 500,
            ..BotConfig::default()
        };
        let mut engine = BotEngine::new(cfg);
        let t0 = Instant::now();

        let s1 = engine.step(CaptureOutcome::Frame(frame_league_hub()), t0);
        assert!(matches!(s1.action, BotAction::Click(_)));
        assert_eq!(engine.matches_completed(), 0);

        let s2 = engine.step(
            CaptureOutcome::Frame(frame_simulating()),
            t0 + Duration::from_secs(2),
        );
        assert_eq!(s2.state, GameState::Simulating);
        assert_eq!(s2.action, BotAction::None);

        let s3 = engine.step(
            CaptureOutcome::Frame(frame_sim_ready()),
            t0 + Duration::from_secs(10),
        );
        assert_eq!(s3.state, GameState::SimReady);
        assert!(matches!(s3.action, BotAction::Click(_)));

        let s4 = engine.step(
            CaptureOutcome::Frame(frame_post_match()),
            t0 + Duration::from_secs(12),
        );
        assert_eq!(s4.state, GameState::PostMatchAction);
        assert!(matches!(s4.action, BotAction::Click(_)));

        // Returning to LeagueHub finishes the match and increments count
        let s5 = engine.step(
            CaptureOutcome::Frame(frame_league_hub()),
            t0 + Duration::from_secs(15),
        );
        assert_eq!(s5.state, GameState::LeagueHub);
        assert_eq!(engine.matches_completed(), 1);
        assert!(matches!(s5.action, BotAction::Click(_)));
    }

    #[test]
    fn alerts_immediately_when_window_minimized_or_not_found() {
        let mut engine = BotEngine::new(BotConfig::default());
        let t0 = Instant::now();

        let min_step = engine.step(CaptureOutcome::WindowMinimized, t0);
        assert_eq!(min_step.action, BotAction::None);
        assert_eq!(min_step.alert, Some(AlertReason::WindowMinimized));
        assert!(!AlertReason::WindowMinimized.message_th().is_empty());

        let missing_step = engine.step(CaptureOutcome::WindowNotFound, t0 + Duration::from_secs(1));
        assert_eq!(missing_step.action, BotAction::None);
        assert_eq!(missing_step.alert, Some(AlertReason::WindowNotFound));

        let err_step = engine.step(
            CaptureOutcome::CaptureFailed("black frame".into()),
            t0 + Duration::from_secs(2),
        );
        assert_eq!(err_step.action, BotAction::None);
        assert_eq!(
            err_step.alert,
            Some(AlertReason::CaptureFailed("black frame".into()))
        );
    }

    #[test]
    fn alerts_when_unknown_screen_exceeds_timeout() {
        let cfg = BotConfig {
            unknown_timeout_secs: 5,
            ..BotConfig::default()
        };
        let mut engine = BotEngine::new(cfg);
        let t0 = Instant::now();

        let s1 = engine.step(CaptureOutcome::Frame(frame_unknown()), t0);
        assert_eq!(s1.state, GameState::Unknown);
        assert_eq!(s1.action, BotAction::None);
        assert!(s1.alert.is_none());

        let s2 = engine.step(
            CaptureOutcome::Frame(frame_unknown()),
            t0 + Duration::from_secs(4),
        );
        assert!(s2.alert.is_none());

        let s3 = engine.step(
            CaptureOutcome::Frame(frame_unknown()),
            t0 + Duration::from_secs(6),
        );
        assert_eq!(s3.action, BotAction::None);
        assert_eq!(s3.alert, Some(AlertReason::UnknownScreenTimeout));
    }

    #[test]
    fn alerts_when_stuck_clicking_same_state_exceeds_limit() {
        let cfg = BotConfig {
            click_cooldown_ms: 500,
            max_same_state_clicks: 3,
            ..BotConfig::default()
        };
        let mut engine = BotEngine::new(cfg);
        let t0 = Instant::now();

        for i in 0..3 {
            let s = engine.step(
                CaptureOutcome::Frame(frame_league_hub()),
                t0 + Duration::from_secs(i),
            );
            assert!(matches!(s.action, BotAction::Click(_)), "click #{i}");
            assert!(s.alert.is_none());
        }

        // Still on LeagueHub after 3 clicks -> StuckState alert, no more clicking
        let stuck = engine.step(
            CaptureOutcome::Frame(frame_league_hub()),
            t0 + Duration::from_secs(3),
        );
        assert_eq!(stuck.action, BotAction::None);
        assert_eq!(
            stuck.alert,
            Some(AlertReason::StuckState {
                state: GameState::LeagueHub,
                clicks: 3,
            })
        );
    }

    #[test]
    fn alerts_when_simulation_exceeds_timeout() {
        let cfg = BotConfig {
            sim_timeout_secs: 30,
            ..BotConfig::default()
        };
        let mut engine = BotEngine::new(cfg);
        let t0 = Instant::now();

        let s1 = engine.step(CaptureOutcome::Frame(frame_simulating()), t0);
        assert!(s1.alert.is_none());

        let s2 = engine.step(
            CaptureOutcome::Frame(frame_simulating()),
            t0 + Duration::from_secs(31),
        );
        assert_eq!(s2.action, BotAction::None);
        assert_eq!(s2.alert, Some(AlertReason::SimulationTimeout));
    }

    #[test]
    fn alerts_when_max_matches_reached() {
        let cfg = BotConfig {
            click_cooldown_ms: 500,
            max_matches: 1,
            ..BotConfig::default()
        };
        let mut engine = BotEngine::new(cfg);
        let t0 = Instant::now();

        engine.step(CaptureOutcome::Frame(frame_league_hub()), t0);
        engine.step(
            CaptureOutcome::Frame(frame_simulating()),
            t0 + Duration::from_secs(1),
        );
        let done = engine.step(
            CaptureOutcome::Frame(frame_league_hub()),
            t0 + Duration::from_secs(5),
        );
        assert_eq!(engine.matches_completed(), 1);
        assert_eq!(done.action, BotAction::None);
        assert_eq!(done.alert, Some(AlertReason::MaxMatchesReached(1)));
    }

    #[test]
    fn clicks_cup_result_action_and_counts_match_on_return_to_league_hub() {
        let cfg = BotConfig {
            click_cooldown_ms: 300,
            max_same_state_clicks: 2,
            ..BotConfig::default()
        };
        let mut engine = BotEngine::new(cfg);
        let t0 = Instant::now();

        engine.step(CaptureOutcome::Frame(frame_league_hub()), t0);
        engine.step(
            CaptureOutcome::Frame(frame_simulating()),
            t0 + Duration::from_secs(1),
        );
        // 2 clicks in PostMatchAction
        let p1 = engine.step(
            CaptureOutcome::Frame(frame_post_match()),
            t0 + Duration::from_secs(2),
        );
        assert!(matches!(p1.action, BotAction::Click(_)));
        let p2 = engine.step(
            CaptureOutcome::Frame(frame_post_match()),
            t0 + Duration::from_secs(3),
        );
        assert!(matches!(p2.action, BotAction::Click(_)));

        // Transitioning to CupResultAction resets same_state_clicks and clicks the cup icon
        let c1 = engine.step(
            CaptureOutcome::Frame(frame_cup_result()),
            t0 + Duration::from_secs(4),
        );
        assert_eq!(c1.state, GameState::CupResultAction);
        assert!(matches!(c1.action, BotAction::Click(_)));
        assert!(c1.alert.is_none());

        let back = engine.step(
            CaptureOutcome::Frame(frame_league_hub()),
            t0 + Duration::from_secs(5),
        );
        assert_eq!(back.state, GameState::LeagueHub);
        assert_eq!(engine.matches_completed(), 1);
    }

    #[test]
    fn alerts_immediately_on_contract_renewal_when_auto_renew_disabled() {
        let cfg = BotConfig {
            auto_renew_contract: false,
            ..BotConfig::default()
        };
        let mut engine = BotEngine::new(cfg);
        let t0 = Instant::now();

        let step = engine.step(CaptureOutcome::Frame(frame_contract_renewal()), t0);
        assert_eq!(step.state, GameState::ContractRenewal);
        assert_eq!(step.action, BotAction::None);
        assert_eq!(step.alert, Some(AlertReason::ContractRenewalRequired));
        assert!(!AlertReason::ContractRenewalRequired.message_th().is_empty());
    }

    #[test]
    fn clicks_renew_on_contract_renewal_when_auto_renew_enabled_and_guards_stuck() {
        let cfg = BotConfig {
            auto_renew_contract: true,
            click_cooldown_ms: 300,
            max_same_state_clicks: 2,
            ..BotConfig::default()
        };
        let mut engine = BotEngine::new(cfg);
        let t0 = Instant::now();

        let s1 = engine.step(CaptureOutcome::Frame(frame_contract_renewal()), t0);
        assert_eq!(s1.state, GameState::ContractRenewal);
        assert!(matches!(s1.action, BotAction::Click(_)));
        assert!(s1.alert.is_none());

        let s2 = engine.step(
            CaptureOutcome::Frame(frame_contract_renewal()),
            t0 + Duration::from_secs(1),
        );
        assert!(matches!(s2.action, BotAction::Click(_)));
        assert!(s2.alert.is_none());

        // Still stuck on contract popup (e.g. insufficient EP) -> StuckState alert
        let s3 = engine.step(
            CaptureOutcome::Frame(frame_contract_renewal()),
            t0 + Duration::from_secs(2),
        );
        assert_eq!(s3.action, BotAction::None);
        assert_eq!(
            s3.alert,
            Some(AlertReason::StuckState {
                state: GameState::ContractRenewal,
                clicks: 2,
            })
        );
    }

    #[test]
    fn clicks_accept_on_level_up_popup_without_losing_match_progress() {
        let cfg = BotConfig {
            click_cooldown_ms: 300,
            ..BotConfig::default()
        };
        let mut engine = BotEngine::new(cfg);
        let t0 = Instant::now();

        engine.step(CaptureOutcome::Frame(frame_league_hub()), t0);
        engine.step(
            CaptureOutcome::Frame(frame_simulating()),
            t0 + Duration::from_secs(1),
        );
        let lvl = engine.step(
            CaptureOutcome::Frame(frame_level_up_popup()),
            t0 + Duration::from_secs(2),
        );
        assert_eq!(lvl.state, GameState::LevelUpPopup);
        assert!(matches!(lvl.action, BotAction::Click(_)));
        assert!(lvl.alert.is_none());

        let back = engine.step(
            CaptureOutcome::Frame(frame_league_hub()),
            t0 + Duration::from_secs(4),
        );
        assert_eq!(back.state, GameState::LeagueHub);
        assert_eq!(engine.matches_completed(), 1);
    }

    #[test]
    fn clicks_accept_on_notice_popup_after_contract_renewal_and_continues() {
        let cfg = BotConfig {
            auto_renew_contract: true,
            click_cooldown_ms: 300,
            ..BotConfig::default()
        };
        let mut engine = BotEngine::new(cfg);
        let t0 = Instant::now();

        let renew = engine.step(CaptureOutcome::Frame(frame_contract_renewal()), t0);
        assert_eq!(renew.state, GameState::ContractRenewal);
        assert!(matches!(renew.action, BotAction::Click(_)));
        assert!(renew.alert.is_none());

        let notice = engine.step(
            CaptureOutcome::Frame(frame_notice_popup()),
            t0 + Duration::from_secs(1),
        );
        assert_eq!(notice.state, GameState::NoticePopup);
        assert!(matches!(notice.action, BotAction::Click(_)));
        assert!(notice.alert.is_none());

        let hub = engine.step(
            CaptureOutcome::Frame(frame_league_hub()),
            t0 + Duration::from_secs(2),
        );
        assert_eq!(hub.state, GameState::LeagueHub);
        assert!(matches!(hub.action, BotAction::Click(_)));
        assert!(hub.alert.is_none());
    }

    #[test]
    fn alerts_stuck_when_notice_popup_loops_repeatedly_with_league_hub() {
        let cfg = BotConfig {
            click_cooldown_ms: 300,
            max_same_state_clicks: 8,
            ..BotConfig::default()
        };
        let mut engine = BotEngine::new(cfg);
        let t0 = Instant::now();
        let mut t = t0;

        // Alternate LeagueHub -> NoticePopup without ever making simulation progress
        let mut triggered_alert = None;
        for _ in 0..5 {
            let h = engine.step(CaptureOutcome::Frame(frame_league_hub()), t);
            t += Duration::from_secs(1);
            if h.alert.is_some() {
                triggered_alert = h.alert;
                break;
            }
            let n = engine.step(CaptureOutcome::Frame(frame_notice_popup()), t);
            t += Duration::from_secs(1);
            if n.alert.is_some() {
                triggered_alert = n.alert;
                break;
            }
        }

        assert!(
            matches!(
                triggered_alert,
                Some(AlertReason::StuckState {
                    state: GameState::NoticePopup,
                    ..
                })
            ),
            "expected StuckState alert on repeated LeagueHub <-> NoticePopup loop, got {triggered_alert:?}"
        );
    }

    #[test]
    fn waits_through_temporary_black_loading_screen_without_alerting() {
        let cfg = BotConfig {
            click_cooldown_ms: 300,
            unknown_timeout_secs: 5,
            ..BotConfig::default()
        };
        let mut engine = BotEngine::new(cfg);
        let t0 = Instant::now();

        engine.step(CaptureOutcome::Frame(frame_league_hub()), t0);
        engine.step(
            CaptureOutcome::Frame(frame_simulating()),
            t0 + Duration::from_secs(1),
        );

        // Temporary 7-second black loading screen (< 2 * 5s = 10s) must NOT alert or click
        let b1 = engine.step(CaptureOutcome::BlackFrame, t0 + Duration::from_secs(2));
        assert_eq!(b1.action, BotAction::None);
        assert!(b1.alert.is_none());

        let b2 = engine.step(CaptureOutcome::BlackFrame, t0 + Duration::from_secs(9));
        assert_eq!(b2.action, BotAction::None);
        assert!(b2.alert.is_none());

        // Screen finishes loading -> resumes normally and still counts match
        let p1 = engine.step(
            CaptureOutcome::Frame(frame_post_match()),
            t0 + Duration::from_secs(10),
        );
        assert_eq!(p1.state, GameState::PostMatchAction);
        assert!(matches!(p1.action, BotAction::Click(_)));
        assert!(p1.alert.is_none());

        let back = engine.step(
            CaptureOutcome::Frame(frame_league_hub()),
            t0 + Duration::from_secs(12),
        );
        assert_eq!(back.state, GameState::LeagueHub);
        assert_eq!(engine.matches_completed(), 1);
    }

    #[test]
    fn alerts_when_black_screen_persists_beyond_timeout() {
        let cfg = BotConfig {
            black_screen_timeout_secs: 10,
            ..BotConfig::default()
        };
        let mut engine = BotEngine::new(cfg);
        let t0 = Instant::now();

        let b1 = engine.step(CaptureOutcome::BlackFrame, t0);
        assert_eq!(b1.action, BotAction::None);
        assert!(b1.alert.is_none());

        let b2 = engine.step(CaptureOutcome::BlackFrame, t0 + Duration::from_secs(9));
        assert!(b2.alert.is_none());

        let b3 = engine.step(CaptureOutcome::BlackFrame, t0 + Duration::from_secs(11));
        assert_eq!(b3.action, BotAction::None);
        assert_eq!(b3.alert, Some(AlertReason::BlackScreenTimeout));
        assert!(!AlertReason::BlackScreenTimeout.message_th().is_empty());
    }

    #[test]
    fn black_screen_timeout_uses_dedicated_config_independently_of_unknown_timeout() {
        let cfg = BotConfig {
            unknown_timeout_secs: 3,
            black_screen_timeout_secs: 15,
            ..BotConfig::default()
        };
        let mut engine = BotEngine::new(cfg);
        let t0 = Instant::now();

        let b1 = engine.step(CaptureOutcome::BlackFrame, t0);
        assert!(b1.alert.is_none());

        // Past 2 * unknown_timeout_secs (6s), still within black_screen_timeout_secs (15s) -> must NOT alert
        let b2 = engine.step(CaptureOutcome::BlackFrame, t0 + Duration::from_secs(10));
        assert_eq!(b2.action, BotAction::None);
        assert!(b2.alert.is_none());

        // Past black_screen_timeout_secs (15s) -> alerts BlackScreenTimeout
        let b3 = engine.step(CaptureOutcome::BlackFrame, t0 + Duration::from_secs(16));
        assert_eq!(b3.action, BotAction::None);
        assert_eq!(b3.alert, Some(AlertReason::BlackScreenTimeout));
    }

    #[test]
    fn logs_state_transitions_and_black_screen_recovery_duration() {
        let cfg = BotConfig {
            black_screen_timeout_secs: 30,
            click_cooldown_ms: 300,
            ..BotConfig::default()
        };
        let mut engine = BotEngine::new(cfg);
        let t0 = Instant::now();

        engine.step(CaptureOutcome::Frame(frame_league_hub()), t0);

        let sim = engine.step(
            CaptureOutcome::Frame(frame_simulating()),
            t0 + Duration::from_secs(1),
        );
        let sim_log = sim
            .log
            .expect("transitioning into Simulating should emit a state-transition log");
        assert!(sim_log.contains("กำลังจำลอง"));

        let b1 = engine.step(CaptureOutcome::BlackFrame, t0 + Duration::from_secs(2));
        let b1_log = b1.log.expect("entering BlackFrame should emit log");
        assert!(
            b1_log.contains("30"),
            "black screen log should mention configured timeout (30s), got: {b1_log}"
        );

        let rec = engine.step(
            CaptureOutcome::Frame(frame_post_match()),
            t0 + Duration::from_secs(6),
        );
        let rec_log = rec.log.expect("recovering from BlackFrame should emit log");
        assert!(
            rec_log.contains("4") && rec_log.contains("จอดำ"),
            "recovery log should mention black duration (4s), got: {rec_log}"
        );
    }
}
