# FIFA Online 3 League Autoclick Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build a Windows Rust desktop application with an `egui` control UI that automates FIFA Online 3 League & Ultimate Cup simulation in the background and alerts the user on unexpected screens or stuck states.

**Architecture:** Pure-Rust crate split into a testable library (`src/lib.rs`) and thin GUI binary (`src/main.rs`). Screen state detection (`detector.rs`) and state-machine logic (`engine.rs`) are pure and offline-testable against all 10 reference screenshots (`screenshots/auto1.png`–`auto10.png`), while Win32 background capture (`PrintWindow`), click injection (`PostMessageW` / `SendInput` fallback), alerts (`MessageBoxW` + `MessageBeep`), worker threading, and `eframe`/`egui` UI live in focused modules.

**Tech Stack:** Rust (edition 2024), `eframe`/`egui`, `windows` (Win32 APIs), `image` (PNG loading for tests & frame utilities).

**Spec:** [docs/superpowers/specs/2026-12-10-fo3-league-autoclick-design.md](../specs/2026-12-10-fo3-league-autoclick-design.md)

## Global Constraints

- Target platform: Windows x86_64, builds with pure `cargo build --release` and tests with `cargo test`.
- Target game window title substring default: `Project FIFA ONLINE 3 TH`.
- Reference client area: `1920x1080` (cropped at `(1, 26)` from `1922x1107` screenshots); all detection & click coordinates are normalized `0.0..=1.0`.
- Strict TDD (`RED -> GREEN -> REFACTOR`) with a separate git commit per task/change.
- Never click blindly on `Unknown` screens; auto-pause and trigger alert message instead.

## Review Focus

- **All-black / minimized capture:** `PrintWindow` may return an all-black buffer even when `IsIconic` is false (e.g. DWM/DirectX occlusion); `detector` must classify all-black frames as `Unknown` and `capture` must flag all-black frames.
- **Solid-yellow / non-game bright window:** A bright yellow popup or unrelated window must NOT false-positive as `LeagueHub` or `PostMatchAction`; detector checks both button color and contrasting surrounding regions.
- **Zero-dimension or truncated frame buffer:** `RgbaFrame` with `width == 0`, `height == 0`, or insufficient `data.len()` must return `GameState::Unknown` without panicking.
- **Repeated clicks with no state transition (e.g. 0 simulation tickets):** `BotEngine` must pause and emit `AlertReason::StuckState` after `max_same_state_clicks` instead of looping forever.
- **Post-match button position shift (`auto6`–`auto10`):** `PostMatchAction` must click the centroid of the detected yellow button so `auto9` (shifted left) and `auto10` (shifted up) are both clicked accurately inside the button bounds.

---

### Task 1: Crate Dependencies & `BotConfig` Validation

**Files:**
- Modify: `Cargo.toml`
- Create: `src/lib.rs`
- Create: `src/config.rs`

**Interfaces:**
- Produces:
  - `pub enum InputMode { BackgroundPostMessage, ForegroundSendInput }`
  - `pub struct BotConfig { pub window_title: String, pub poll_interval_ms: u64, pub click_cooldown_ms: u64, pub unknown_timeout_secs: u64, pub sim_timeout_secs: u64, pub max_same_state_clicks: u32, pub max_matches: u32, pub input_mode: InputMode, pub popup_alert_enabled: bool, pub sound_enabled: bool }`
  - `impl Default for BotConfig`
  - `impl BotConfig { pub fn sanitized(&self) -> Self }`

- [ ] **Step 1: Add dependencies to `Cargo.toml` and declare `pub mod config;` in `src/lib.rs`**
  - Dependencies: `eframe = "0.31"`, `image = { version = "0.25", default-features = false, features = ["png"] }`, `windows = { version = "0.58", features = ["Win32_Foundation", "Win32_Graphics_Gdi", "Win32_Storage_Xps", "Win32_System_Diagnostics_Debug", "Win32_UI_Input_KeyboardAndMouse", "Win32_UI_WindowsAndMessaging"] }`.
- [ ] **Step 2 (RED): Write failing unit tests in `src/config.rs`**
  - `default_config_targets_fo3_and_background_mode`
  - `sanitized_clamps_unsafe_zero_values_to_minimums`
  - `sanitized_preserves_valid_custom_values`
- [ ] **Step 3: Run `cargo test config` and verify FAIL**
- [ ] **Step 4 (GREEN): Implement `InputMode`, `BotConfig`, `Default`, and `sanitized()`**
  - Defaults: `window_title = "Project FIFA ONLINE 3 TH"`, `poll_interval_ms = 500`, `click_cooldown_ms = 1200`, `unknown_timeout_secs = 10`, `sim_timeout_secs = 120`, `max_same_state_clicks = 8`, `max_matches = 0`, `input_mode = InputMode::BackgroundPostMessage`, `popup_alert_enabled = true`, `sound_enabled = true`.
  - Clamps: `poll_interval_ms >= 100`, `click_cooldown_ms >= 300`, `unknown_timeout_secs >= 3`, `sim_timeout_secs >= 15`, `max_same_state_clicks >= 2`, empty `window_title` falls back to default.
- [ ] **Step 5 (REFACTOR): Clean up constants and run `cargo test`**
- [ ] **Step 6: Commit** (`feat: add crate dependencies and BotConfig with validation`)

---

### Task 2: Frame Buffer & Screen State Detector (`src/detector.rs`)

**Files:**
- Modify: `src/lib.rs`
- Create: `src/detector.rs`

**Interfaces:**
- Produces:
  - `pub struct RgbaFrame { pub width: u32, pub height: u32, pub data: Vec<u8> }`
  - `impl RgbaFrame { pub fn new(width: u32, height: u32, data: Vec<u8>) -> Self; pub fn is_valid(&self) -> bool; pub fn pixel(&self, x: u32, y: u32) -> [u8; 4]; pub fn crop(&self, x: u32, y: u32, w: u32, h: u32) -> Self; pub fn is_all_black(&self) -> bool }`
  - `pub struct ClickTarget { pub norm_x: f32, pub norm_y: f32 }`
  - `impl ClickTarget { pub fn to_client_coords(&self, width: u32, height: u32) -> (i32, i32) }`
  - `pub enum GameState { LeagueHub, Simulating, SimReady, PostMatchAction, Unknown }`
  - `impl GameState { pub fn label_th(&self) -> &'static str }`
  - `pub struct DetectionResult { pub state: GameState, pub click_target: Option<ClickTarget> }`
  - `pub fn classify_frame(frame: &RgbaFrame) -> DetectionResult`

- [ ] **Step 1 (RED): Write failing tests in `src/detector.rs`**
  - `classifies_auto1_and_auto2_as_league_hub_with_simulate_button_target`
  - `classifies_auto3_and_auto4_as_simulating_with_no_click_target`
  - `classifies_auto5_as_sim_ready_with_result_triangle_target`
  - `classifies_auto6_to_auto10_as_post_match_action_with_button_centroid` (verifies `auto6`, `auto7`, `auto8`, `auto9`, `auto10` all classify as `PostMatchAction` and their click target falls inside each screen's yellow button)
  - `classifies_black_empty_and_solid_yellow_frames_as_unknown`
- [ ] **Step 2: Run `cargo test detector` and verify FAIL**
- [ ] **Step 3 (GREEN): Implement `RgbaFrame`, `ClickTarget`, `GameState`, and `classify_frame`**
  - Check frame validity & all-black guard first -> `Unknown`.
  - Check `LeagueHub`: high yellow ratio in `x: 0.695..0.829, y: 0.872..0.915`, high white/light-gray ratio in `x: 0.580..0.692, y: 0.872..0.915`, and dark non-yellow background above (`x: 0.580..0.829, y: 0.800..0.840`) to prevent solid-yellow false positives. Target: `(0.636, 0.894)`.
  - Check `PostMatchAction`: high yellow coverage in `x: 0.745..0.830, y: 0.945..0.988` AND dark/non-yellow margin above (`x: 0.745..0.830, y: 0.900..0.925`); compute centroid of yellow pixels in `x: 0.735..0.855, y: 0.935..0.996`.
  - Check `SimReady`: yellow triangle pixels in `x: 0.831..0.851, y: 0.949..0.971` AND dark bottom bar in `x: 0.250..0.750, y: 0.935..0.990`. Target: `(0.841, 0.960)`.
  - Check `Simulating`: dark bottom bar (`x: 0.250..0.750, y: 0.935..0.990`), dark top-left/right simulation arena corners, and subtle gold horizontal divider line around `y: 0.923..0.931` across `x: 0.250..0.750`.
  - Fallback -> `Unknown`.
- [ ] **Step 4: Run `cargo test` and verify all 10 screenshots + edge cases PASS**
- [ ] **Step 5 (REFACTOR): Extract normalized ROI sampling helpers & clean up**
- [ ] **Step 6: Commit** (`feat: implement screen state detector with screenshot tests`)

---

### Task 3: Deterministic Bot State Machine (`src/engine.rs`)

**Files:**
- Modify: `src/lib.rs`
- Create: `src/engine.rs`

**Interfaces:**
- Consumes: `crate::config::BotConfig`, `crate::detector::{classify_frame, ClickTarget, GameState, RgbaFrame}`
- Produces:
  - `pub enum CaptureOutcome { Frame(RgbaFrame), WindowNotFound, WindowMinimized, CaptureFailed(String) }`
  - `pub enum AlertReason { WindowNotFound, WindowMinimized, CaptureFailed(String), UnknownScreenTimeout, SimulationTimeout, StuckState { state: GameState, clicks: u32 }, MaxMatchesReached(u32) }`
  - `impl AlertReason { pub fn message_th(&self) -> String }`
  - `pub enum BotAction { None, Click(ClickTarget) }`
  - `pub struct EngineStep { pub state: GameState, pub action: BotAction, pub alert: Option<AlertReason>, pub log: Option<String> }`
  - `pub struct BotEngine { ... }`
  - `impl BotEngine { pub fn new(config: BotConfig) -> Self; pub fn update_config(&mut self, config: BotConfig); pub fn reset(&mut self); pub fn step(&mut self, outcome: CaptureOutcome, now: Instant) -> EngineStep; pub fn matches_completed(&self) -> u32; pub fn last_state(&self) -> GameState }`

- [ ] **Step 1 (RED): Write failing tests in `src/engine.rs`**
  - `clicks_league_hub_and_respects_click_cooldown`
  - `waits_during_simulating_and_counts_match_on_return_to_league_hub`
  - `alerts_immediately_when_window_minimized_or_not_found`
  - `alerts_when_unknown_screen_exceeds_timeout`
  - `alerts_when_stuck_clicking_same_state_exceeds_limit`
  - `alerts_when_simulation_exceeds_timeout`
  - `alerts_when_max_matches_reached`
- [ ] **Step 2: Run `cargo test engine` and verify FAIL**
- [ ] **Step 3 (GREEN): Implement `BotEngine` and `AlertReason`**
- [ ] **Step 4: Run `cargo test` and verify PASS**
- [ ] **Step 5 (REFACTOR): Simplify timer/state transition helpers and re-run `cargo test`**
- [ ] **Step 6: Commit** (`feat: implement deterministic bot state machine with alert triggers`)

---

### Task 4: Win32 Capture, Input Sender & Alert System (`src/capture.rs`, `src/input.rs`, `src/alert.rs`)

**Files:**
- Modify: `src/lib.rs`
- Create: `src/capture.rs`
- Create: `src/input.rs`
- Create: `src/alert.rs`

**Interfaces:**
- Consumes: `crate::config::InputMode`, `crate::detector::RgbaFrame`, `crate::engine::CaptureOutcome`
- Produces:
  - `capture::WindowInfo { pub hwnd: isize, pub title: String, pub width: u32, pub height: u32, pub minimized: bool }`
  - `capture::title_matches(title: &str, filter: &str) -> bool`
  - `capture::find_game_window(title_substr: &str) -> Option<WindowInfo>`
  - `capture::capture_client_frame(hwnd: isize) -> CaptureOutcome`
  - `input::pack_lparam(x: i32, y: i32) -> isize`
  - `input::send_click(hwnd: isize, x: i32, y: i32, mode: InputMode) -> Result<(), String>`
  - `alert::trigger_alert(title: &str, message: &str, popup: bool, sound: bool)`

- [ ] **Step 1 (RED): Write failing unit tests in `src/capture.rs` and `src/input.rs`**
  - `capture::title_matches_is_case_insensitive_substring`
  - `capture::find_game_window_returns_none_for_nonexistent_title`
  - `input::pack_lparam_encodes_x_low_word_and_y_high_word`
- [ ] **Step 2: Run `cargo test capture` and `cargo test input` and verify FAIL**
- [ ] **Step 3 (GREEN): Implement `capture.rs`, `input.rs`, `alert.rs`**
  - `capture.rs`: `EnumWindows` + `GetWindowTextW` + `IsWindowVisible` + `IsIconic` + `GetClientRect` + `PrintWindow(hwnd, mem_dc, PW_CLIENTONLY | PW_RENDERFULLCONTENT)` with fallback to `PW_CLIENTONLY`, top-down 32-bit DIB section converted BGRA → RGBA.
  - `input.rs`: `PostMessageW` (`WM_MOUSEMOVE`, `WM_LBUTTONDOWN`, sleep 40ms, `WM_LBUTTONUP`) for `BackgroundPostMessage`; `SetForegroundWindow` + `ClientToScreen` + `SendInput` mouse move/down/up for `ForegroundSendInput`.
  - `alert.rs`: Spawn detached thread calling `MessageBoxW(None, msg, title, MB_OK | MB_ICONWARNING | MB_TOPMOST | MB_SETFOREGROUND)` when `popup` is true; `MessageBeep(MB_ICONEXCLAMATION)` when `sound` is true.
- [ ] **Step 4: Run `cargo test` and verify PASS**
- [ ] **Step 5 (REFACTOR): Guard GDI resource cleanup cleanly (RAII drop wrapper for HDC/HBITMAP) and re-run `cargo test`**
- [ ] **Step 6: Commit** (`feat: add Win32 background capture, input sender, and alert popup`)

---

### Task 5: Background Worker Thread (`src/worker.rs`)

**Files:**
- Modify: `src/lib.rs`
- Create: `src/worker.rs`

**Interfaces:**
- Consumes: `BotConfig`, `BotEngine`, `CaptureOutcome`, `GameState`, `AlertReason`, `WindowInfo`, `capture`, `input`, `alert`
- Produces:
  - `pub trait GameBackend: Send + 'static { fn find_window(&self, title: &str) -> Option<WindowInfo>; fn capture(&self, hwnd: isize) -> CaptureOutcome; fn click(&self, hwnd: isize, x: i32, y: i32, mode: InputMode) -> Result<(), String>; fn notify_alert(&self, title: &str, message: &str, popup: bool, sound: bool); }`
  - `pub struct Win32Backend;`
  - `pub enum RunStatus { Stopped, Running, Paused, Alerted }`
  - `pub struct BotSnapshot { pub status: RunStatus, pub window_found: bool, pub window_minimized: bool, pub window_title_actual: String, pub window_size: (u32, u32), pub current_state: GameState, pub matches_completed: u32, pub active_alert: Option<String>, pub logs: Vec<String> }`
  - `pub enum WorkerCommand { Start, Pause, Stop, UpdateConfig(BotConfig), DismissAlert, TestCapture, TestClick, Shutdown }`
  - `pub struct BotHandle { ... }` with `spawn_with_backend`, `spawn_win32`, `send(&self, cmd: WorkerCommand)`, `snapshot(&self) -> BotSnapshot`

- [ ] **Step 1 (RED): Write failing tests in `src/worker.rs` using a `FakeBackend`**
  - `worker_clicks_detected_button_when_running`
  - `worker_pauses_and_notifies_on_alert_then_resumes_after_dismiss`
  - `worker_test_capture_updates_state_without_clicking`
- [ ] **Step 2: Run `cargo test worker` and verify FAIL**
- [ ] **Step 3 (GREEN): Implement `GameBackend`, `Win32Backend`, `BotSnapshot`, `WorkerCommand`, `BotHandle`**
- [ ] **Step 4: Run `cargo test` and verify PASS**
- [ ] **Step 5 (REFACTOR): Keep log buffer bounded (max 100 entries) and ensure clean shutdown on Drop; re-run `cargo test`**
- [ ] **Step 6: Commit** (`feat: add background bot worker with command channel and snapshot state`)

---

### Task 6: Native `egui` Thai Control UI & Main Entry Point (`src/ui.rs`, `src/main.rs`)

**Files:**
- Modify: `src/lib.rs`
- Create: `src/ui.rs`
- Modify: `src/main.rs`

**Interfaces:**
- Consumes: `BotConfig`, `InputMode`, `BotHandle`, `BotSnapshot`, `RunStatus`, `WorkerCommand`
- Produces:
  - `pub struct Fo3App` implementing `eframe::App`
  - `pub fn configure_thai_fonts(ctx: &egui::Context)`
  - `src/main.rs` launching `eframe::run_native("FO3 League Autoclick", ...)`

- [ ] **Step 1 (RED): Write failing unit test in `src/ui.rs`**
  - `status_badge_returns_expected_thai_labels_for_all_run_statuses`
- [ ] **Step 2: Run `cargo test ui` and verify FAIL**
- [ ] **Step 3 (GREEN): Implement `src/ui.rs` and `src/main.rs`**
  - Load Windows Thai font (`C:\Windows\Fonts\leelawui.ttf`, fallback `tahoma.ttf`) into `egui::FontDefinitions`.
  - Render: Status bar (window found/size/minimized), Start / Pause / Stop buttons, Alert banner with "รับทราบ" button, Match counter & current detected state, Collapsible Settings panel, Diagnostic buttons ("ทดสอบจับภาพ", "ทดสอบคลิก"), and scrolling log box.
- [ ] **Step 4: Run `cargo test` and `cargo build --release` and verify both succeed cleanly with zero warnings**
- [ ] **Step 5: Commit** (`feat: add egui Thai control UI and wire main entry point`)
