# AGENTS.md

Guidelines for agents and contributors working on **FIFA Online 3 League Autoclick (`fo3autoclick`)**.

## Project Overview

- **Language & Platform:** Rust (edition 2024) targeting Windows (`x86_64-pc-windows-msvc`).
- **Purpose:** Native desktop GUI (`eframe`/`egui`) that automates FIFA Online 3 League & Ultimate Cup simulation in the background (`PrintWindow` + `PostMessageW`) and pauses with an alert popup/sound on unrecognized or stuck screens.
- **Specs & Plans:**
  - Design spec: `docs/superpowers/specs/2026-12-10-fo3-league-autoclick-design.md`
  - Implementation plan: `docs/superpowers/plans/2026-12-10-fo3-league-autoclick.md`
- **Reference Fixtures:** `screenshots/auto1.png`–`auto10.png` (`1922x1107` window captures; `1920x1080` client area at offset `(1, 26)`).

## Development Workflow

1. **Strict TDD (`RED -> GREEN -> REFACTOR`)**:
   - Write a failing test first and run `cargo test` to observe the failure.
   - Implement the minimal code to make the test pass (`cargo test`).
   - Refactor cleanly while keeping the entire test suite green with zero warnings.
2. **Small, Atomic Commits**:
   - Create a separate commit for every logical change / completed task.
   - Use conventional commit prefixes (`feat:`, `fix:`, `refactor:`, `test:`, `docs:`).
3. **Offline Testability**:
   - Keep detection (`src/detector.rs`) and state-machine (`src/engine.rs`) pure Rust with no direct Win32 calls so `cargo test` runs deterministically without needing the game open.
   - Wrap Win32 I/O behind the `GameBackend` trait (`src/worker.rs`) for worker tests.

## Key Architecture & Invariants

- **Coordinates:** All detection ROIs and click targets use normalized client-area coordinates (`0.0..=1.0`). `PrintWindow` captures client-only (`PW_CLIENTONLY | PW_RENDERFULLCONTENT`) so pixels map 1:1 to `PostMessageW` client coordinates.
- **Safety First:** Never click blindly on `GameState::Unknown`. On unknown timeout, stuck repeated clicks, minimized window (`IsIconic`), or black frames, auto-pause and trigger an alert.
- **Thai UI Support:** Load a Windows Thai system font (`leelawui.ttf` / `tahoma.ttf`) into `egui` so Thai text renders without missing glyphs.

## Build & Verification Commands

```powershell
cargo test
cargo build --release
```
