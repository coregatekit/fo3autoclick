pub const DEFAULT_WINDOW_TITLE: &str = "Project FIFA ONLINE 3 TH";
pub const DEFAULT_POLL_INTERVAL_MS: u64 = 500;
pub const DEFAULT_CLICK_COOLDOWN_MS: u64 = 1200;
pub const DEFAULT_UNKNOWN_TIMEOUT_SECS: u64 = 10;
pub const DEFAULT_BLACK_SCREEN_TIMEOUT_SECS: u64 = 30;
pub const DEFAULT_SIM_TIMEOUT_SECS: u64 = 120;
pub const DEFAULT_MAX_SAME_STATE_CLICKS: u32 = 8;

pub const MIN_POLL_INTERVAL_MS: u64 = 100;
pub const MIN_CLICK_COOLDOWN_MS: u64 = 300;
pub const MIN_UNKNOWN_TIMEOUT_SECS: u64 = 3;
pub const MIN_BLACK_SCREEN_TIMEOUT_SECS: u64 = 5;
pub const MIN_SIM_TIMEOUT_SECS: u64 = 15;
pub const MIN_MAX_SAME_STATE_CLICKS: u32 = 2;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InputMode {
    BackgroundPostMessage,
    ForegroundSendInput,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct BotConfig {
    pub window_title: String,
    pub poll_interval_ms: u64,
    pub click_cooldown_ms: u64,
    pub unknown_timeout_secs: u64,
    pub black_screen_timeout_secs: u64,
    pub sim_timeout_secs: u64,
    pub max_same_state_clicks: u32,
    pub max_matches: u32,
    pub input_mode: InputMode,
    pub popup_alert_enabled: bool,
    pub sound_enabled: bool,
    pub auto_renew_contract: bool,
}

impl Default for BotConfig {
    fn default() -> Self {
        Self {
            window_title: DEFAULT_WINDOW_TITLE.to_string(),
            poll_interval_ms: DEFAULT_POLL_INTERVAL_MS,
            click_cooldown_ms: DEFAULT_CLICK_COOLDOWN_MS,
            unknown_timeout_secs: DEFAULT_UNKNOWN_TIMEOUT_SECS,
            black_screen_timeout_secs: DEFAULT_BLACK_SCREEN_TIMEOUT_SECS,
            sim_timeout_secs: DEFAULT_SIM_TIMEOUT_SECS,
            max_same_state_clicks: DEFAULT_MAX_SAME_STATE_CLICKS,
            max_matches: 0,
            input_mode: InputMode::BackgroundPostMessage,
            popup_alert_enabled: true,
            sound_enabled: true,
            auto_renew_contract: false,
        }
    }
}

impl BotConfig {
    pub fn sanitized(&self) -> Self {
        let trimmed_title = self.window_title.trim();
        let window_title = if trimmed_title.is_empty() {
            DEFAULT_WINDOW_TITLE.to_string()
        } else {
            trimmed_title.to_string()
        };

        Self {
            window_title,
            poll_interval_ms: self.poll_interval_ms.max(MIN_POLL_INTERVAL_MS),
            click_cooldown_ms: self.click_cooldown_ms.max(MIN_CLICK_COOLDOWN_MS),
            unknown_timeout_secs: self.unknown_timeout_secs.max(MIN_UNKNOWN_TIMEOUT_SECS),
            black_screen_timeout_secs: self
                .black_screen_timeout_secs
                .max(MIN_BLACK_SCREEN_TIMEOUT_SECS),
            sim_timeout_secs: self.sim_timeout_secs.max(MIN_SIM_TIMEOUT_SECS),
            max_same_state_clicks: self.max_same_state_clicks.max(MIN_MAX_SAME_STATE_CLICKS),
            max_matches: self.max_matches,
            input_mode: self.input_mode,
            popup_alert_enabled: self.popup_alert_enabled,
            sound_enabled: self.sound_enabled,
            auto_renew_contract: self.auto_renew_contract,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_config_targets_fo3_and_background_mode() {
        let cfg = BotConfig::default();
        assert_eq!(cfg.window_title, "Project FIFA ONLINE 3 TH");
        assert_eq!(cfg.poll_interval_ms, 500);
        assert_eq!(cfg.click_cooldown_ms, 1200);
        assert_eq!(cfg.unknown_timeout_secs, 10);
        assert_eq!(cfg.black_screen_timeout_secs, 30);
        assert_eq!(cfg.sim_timeout_secs, 120);
        assert_eq!(cfg.max_same_state_clicks, 8);
        assert_eq!(cfg.max_matches, 0);
        assert_eq!(cfg.input_mode, InputMode::BackgroundPostMessage);
        assert!(cfg.popup_alert_enabled);
        assert!(cfg.sound_enabled);
        assert!(!cfg.auto_renew_contract);
    }

    #[test]
    fn sanitized_clamps_unsafe_zero_values_to_minimums() {
        let raw = BotConfig {
            window_title: "   ".to_string(),
            poll_interval_ms: 0,
            click_cooldown_ms: 50,
            unknown_timeout_secs: 1,
            black_screen_timeout_secs: 1,
            sim_timeout_secs: 5,
            max_same_state_clicks: 0,
            max_matches: 0,
            input_mode: InputMode::BackgroundPostMessage,
            popup_alert_enabled: false,
            sound_enabled: false,
            auto_renew_contract: false,
        };

        let clean = raw.sanitized();
        assert_eq!(clean.window_title, "Project FIFA ONLINE 3 TH");
        assert_eq!(clean.poll_interval_ms, 100);
        assert_eq!(clean.click_cooldown_ms, 300);
        assert_eq!(clean.unknown_timeout_secs, 3);
        assert_eq!(clean.black_screen_timeout_secs, 5);
        assert_eq!(clean.sim_timeout_secs, 15);
        assert_eq!(clean.max_same_state_clicks, 2);
        assert_eq!(clean.max_matches, 0);
        assert!(!clean.popup_alert_enabled);
        assert!(!clean.sound_enabled);
    }

    #[test]
    fn sanitized_preserves_valid_custom_values() {
        let raw = BotConfig {
            window_title: "  FIFA Custom  ".to_string(),
            poll_interval_ms: 750,
            click_cooldown_ms: 1500,
            unknown_timeout_secs: 20,
            black_screen_timeout_secs: 60,
            sim_timeout_secs: 180,
            max_same_state_clicks: 12,
            max_matches: 38,
            input_mode: InputMode::ForegroundSendInput,
            popup_alert_enabled: true,
            sound_enabled: false,
            auto_renew_contract: true,
        };

        let clean = raw.sanitized();
        assert_eq!(clean.window_title, "FIFA Custom");
        assert_eq!(clean.poll_interval_ms, 750);
        assert_eq!(clean.click_cooldown_ms, 1500);
        assert_eq!(clean.unknown_timeout_secs, 20);
        assert_eq!(clean.black_screen_timeout_secs, 60);
        assert_eq!(clean.sim_timeout_secs, 180);
        assert_eq!(clean.max_same_state_clicks, 12);
        assert_eq!(clean.max_matches, 38);
        assert_eq!(clean.input_mode, InputMode::ForegroundSendInput);
        assert!(clean.popup_alert_enabled);
        assert!(!clean.sound_enabled);
        assert!(clean.auto_renew_contract);
    }
}
