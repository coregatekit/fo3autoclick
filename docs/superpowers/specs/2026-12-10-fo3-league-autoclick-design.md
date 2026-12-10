# FIFA Online 3 League Autoclick — Design Specification

**Date:** 2026-12-10  
**Target Platform:** Windows (x86_64), pure Rust (`cargo build --release`)  
**Target Game Window:** `Project FIFA ONLINE 3 TH - Developed by SPEARHEAD` (reference client size `1920x1080`, captured window `1922x1107`)

---

## 1. Intent & Why

The user wants a standalone Windows desktop application written in Rust with a GUI control panel to continuously automate **League Simulation (`จำลองแข่ง`)** in FIFA Online 3 while they switch to other windows and do other work.

Because unexpected screens can interrupt long unattended runs (end of 38-match season, expired player contracts, red cards/injuries, level-up popups, or running out of simulation tickets), the app must detect when it is stuck or on an unrecognized screen, **pause automatically**, and show an **alert message** so the user can intervene without misclicking.

---

## 2. Goals, Non-Goals, and Anti-Goals

### Goals
- **Unattended League Simulation Loop:** Automatically detect and click through the full 1-match loop shown in `screenshots/auto1.png`–`auto10.png`:
  1. **League Hub (`auto1`–`auto2`)**: Click **`จำลองแข่ง`** (`client ~(1222, 965)` / normalized `(0.636, 0.894)`).
  2. **Simulating (`auto3`–`auto4`)**: Wait passively without clicking while the match simulates.
  3. **Simulation Ready (`auto5`)**: Detect when the bottom-right **`ผลแข่ง`** triangle turns bright yellow (`normalized (0.841, 0.960)`) and click it.
  4. **Post-Match & Cup Screens (`auto6` Result → `auto7` Random Reward → `auto8` Reward Done → `auto9` League Table → `auto10` Ultimate Cup Stats)**: Detect the wide bottom-right yellow action button (`ต่อไป` / `สุ่มเลือก` inside `x: 0.735..0.855, y: 0.935..0.996`) and click its detected centroid until returning to League Hub.
- **Background Operation (No Mouse Stealing):** Capture the game window and send clicks while the game is covered by other windows (unfocused / alt-tabbed), using Win32 `PrintWindow` (`PW_RENDERFULLCONTENT`) and `PostMessageW` (`WM_MOUSEMOVE` + `WM_LBUTTONDOWN` + `WM_LBUTTONUP`).
- **Control UI:** Clean, compact native Rust desktop window (`eframe`/`egui`) with:
  - Target window status (Found / Not Found / Minimized warning) and window title filter
  - Start / Pause / Stop controls
  - Live telemetry: current detected state, completed matches counter, elapsed runtime, last action log
  - Configurable settings: poll interval, click delay, stuck/unknown timeout, optional max match limit (`0` = unlimited), sound alert toggle
  - Built-in **Diagnostics** ("Test Capture" showing a mini preview/state result, and "Test Click" to verify background input against the live game)
  - Optional **Input Mode** selector: `Background (PostMessage)` (default) vs `Foreground Fallback (SendInput)` in case a game update/anti-cheat blocks `PostMessage`
- **Alert Message System:** On unknown screen timeout, stuck state (clicking repeatedly with no transition), minimized/black capture, or reaching max match limit:
  - Auto-pause the bot
  - Show a clear alert banner in the UI
  - Trigger a Windows alert popup (`MessageBoxW` on a dedicated non-blocking thread so the UI stays responsive) + optional system beep (`MessageBeep`)

### Non-Goals
- Playing actual matches (`แข่งขัน` / `เริ่มเกม`) or Manager Mode (`โหมดผู้จัดการ`).
- Auto-resolving end-of-season selection, contract renewals, or squad management (these intentionally trigger an alert for manual handling).
- Bypassing anti-cheat kernel drivers or injecting DLLs into the game process.

### Anti-Goals
- **Blind clicking on unknown screens:** Never keep clicking blindly when a screen is unrecognized; misclicking could forfeit a league (`ยอมแพ้ลีก`) or spend EP/items unintentionally.
- **Stealing cursor focus in default mode:** Default background mode must not move the user's physical mouse cursor.
- **Heavy runtime dependencies:** No Node.js, Python, or external OpenCV DLLs required to build or run.

---

## 3. Constraints

- **Windows Minimize Limitation:** When a DirectX window is truly minimized (`IsIconic`), Windows stops compositing its surface and `PrintWindow` returns a black/empty image. The app will detect `IsIconic(hwnd)` immediately and alert the user to keep the game window open behind other windows rather than minimized to the taskbar.
- **Resolution Independence:** All detection regions and click targets use **normalized client-area coordinates** (`0.0..=1.0` derived from the `1920x1080` client area inside the `1922x1107` screenshots), so the bot adapts cleanly to other 16:9 windowed resolutions.
- **Testable Offline:** Core state classification logic must be pure Rust operating on an in-memory RGBA/RGB buffer so it can be unit-tested directly against all 10 reference screenshots (`screenshots/auto1.png`–`auto10.png`) using `cargo test`.

---

## 4. Approaches Considered

1. **Approach 1 (Selected): Native Rust GUI (`eframe`/`egui`) + Normalized Region/Color State Classifier + Win32 Background (`PrintWindow` + `PostMessage`)**
   - *Pros:* Single lightweight `.exe`, pure `cargo build --release`, accurate state detection for every screen, reliable anomaly/alert detection, offline-testable against `screenshots/auto1..9.png`.
   - *Trade-offs:* Requires game window to be behind other windows (not minimized) and depends on the game accepting `PostMessage` (mitigated via built-in Test Click diagnostic and optional Foreground Fallback mode).
2. **Approach 2 (Rejected): Native Rust GUI + Fixed-Timer Blind Autoclicker**
   - *Pros:* Simpler; does not need screen capture.
   - *Trade-offs:* Cannot detect unexpected screens or trigger meaningful alerts; fragile against lag or varying simulation durations.
3. **Approach 3 (Rejected): Tauri (Web UI + Rust Backend)**
   - *Pros:* Flexible HTML/CSS styling.
   - *Trade-offs:* Heavy build chain (Node/npm + WebView2) unnecessary for a compact control panel.

---

## 5. Architecture & Module Design

### Directory / Module Layout
- `src/main.rs` — Application entry point; initializes `eframe` native window with Thai-capable font support (loads Windows system Thai font e.g. `C:\Windows\Fonts\tahoma.ttf` or `segoeui.ttf` + `leelawui.ttf` so Thai labels render crisply in `egui`).
- `src/config.rs` — User-configurable settings (`window_title`, `poll_interval_ms`, `click_cooldown_ms`, `unknown_timeout_secs`, `sim_timeout_secs`, `max_matches`, `input_mode`, `sound_enabled`, `popup_alert_enabled`).
- `src/capture.rs` — Win32 window discovery (`FindWindowW` / `EnumWindows` substring match), client rect lookup (`GetClientRect`), `IsIconic` check, and `PrintWindow` (`PW_CLIENTONLY | PW_RENDERFULLCONTENT`, falling back to `PW_CLIENTONLY`) into an `RgbaFrame { width, height, data }` so captured pixels align 1:1 with `PostMessageW` client coordinates.
- `src/input.rs` — Click sender supporting:
  - `BackgroundPostMessage`: `PostMessageW` with `WM_MOUSEMOVE`, `WM_LBUTTONDOWN`, short hold (~40ms), `WM_LBUTTONUP` using client coordinates packed into `LPARAM`.
  - `ForegroundSendInput` (optional fallback): activates window briefly and sends click via `SendInput`.
- `src/detector.rs` — Pure-Rust state classifier (`GameState` enum):
  - `LeagueHub` (`auto1`, `auto2`): Yellow region at `x: 0.695..0.829, y: 0.872..0.915` AND bright white/light-gray region at `x: 0.580..0.692, y: 0.872..0.915`.
  - `SimReady` (`auto5`): Bright yellow triangle at `x: 0.831..0.851, y: 0.949..0.971` AND NO wide yellow button at `x: 0.745..0.835, y: 0.951..0.994`.
  - `PostMatchAction` (`auto6`, `auto7`, `auto8`, `auto9`, `auto10`): Wide bright yellow button inside `x: 0.735..0.855, y: 0.935..0.996` (specifically verifying strong yellow coverage in `x: 0.745..0.830, y: 0.945..0.985` so it never collides with `SimReady`'s small right-edge triangle), clicking the centroid of detected yellow pixels to handle slight position shifts across League/Cup screens.
  - `Simulating` (`auto3`, `auto4`): Dark match-sim layout (dark bottom footer bar + subtle gold horizontal divider line around `y ≈ 0.925..0.930`, no active yellow buttons).
  - `Unknown`: Anything else (unexpected popup, end-of-season, black/frozen frame, menu outside league).
  - *Unit tests:* Load `screenshots/auto1.png`–`auto10.png`, crop client area `(1, 26, 1920, 1080)`, and assert exact classification for all 10 images plus a synthetic black/unknown image.
- `src/bot.rs` — Background worker thread running the state machine:
  - Polls capture → classifies state → enforces cooldowns → sends click for actionable states (`LeagueHub`, `SimReady`, `PostMatchAction`).
  - Tracks match count (incremented when transitioning out of `LeagueHub` into `Simulating`, or on completing a cycle).
  - Tracks stuck timers:
    - `Unknown` for > `unknown_timeout_secs` (default 10s) → Alert & Pause.
    - `Simulating` for > `sim_timeout_secs` (default 120s) → Alert & Pause.
    - Same clickable state repeated > N clicks (default 8 consecutive clicks without leaving state, e.g., out of tickets on `LeagueHub` or click not registering) → Alert & Pause.
    - Window minimized (`IsIconic`) or closed → Alert & Pause.
    - Reached `max_matches` (when > 0) → Alert & Pause.
  - Communicates state snapshots & logs to UI via `Arc<Mutex<BotSnapshot>>` / `mpsc` commands.
- `src/alert.rs` — Non-blocking Windows alert helper (`MessageBoxW` with `MB_OK | MB_ICONWARNING | MB_TOPMOST` spawned on a detached thread + `MessageBeep`).
- `src/ui.rs` — `eframe::App` implementation with Thai UI labels, status badge, Start/Pause/Stop buttons, settings panel, alert banner with "รับทราบ (Dismiss)", diagnostic buttons ("ทดสอบจับภาพ", "ทดสอบคลิก"), and scrolling event log.

---

## 6. Decisions Left to the Builder

- Exact yellow/white/dark HSV or RGB thresholds tuned against `auto1.png`–`auto9.png` so all 9 reference screenshots pass unit tests with wide safety margins.
- Exact crate versions in `Cargo.toml` (`eframe`, `windows`, `image`, `chrono` or `std::time`).
- Layout polish of the `egui` control panel (default window size ~`420x560`, compact and readable).
