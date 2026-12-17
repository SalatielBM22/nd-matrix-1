---
# ns4-lmcw
title: Fix Windows VST3 Quick Setup file picker crash, paste, and drag-and-drop (#919)
status: completed
type: bug
priority: normal
created_at: 2026-12-17T20:36:50Z
updated_at: 2026-12-17T21:10:46Z
---

## Context
GitHub issue #919 (v0.1.10): On Windows VST3 hosts (REAPER, VSTHost, Renoise), clicking Quick Setup 'Select File...' / 'Select .ns4b...' opens a blank white dialog and crashes or hangs the host because Modern UI overlays call rfd::FileDialog::pick_file() synchronously on the UI thread, re-entering baseview's Win32 RefCell/RwLock. Additionally, pasting paths and drag-and-drop do not work in VST3 mode.

## Higher Goal
Make firmware and Sound Bank selection reliable across all Windows VST3 hosts via non-blocking file dialogs, mouse-accessible clipboard Paste controls, and working drag-and-drop.

## Acceptance Criteria
- [x] Replace all synchronous rfd::FileDialog calls in modern_ui overlays with off-thread PendingPick polling
- [x] Add cross-platform clipboard helper and Paste buttons / context menus in Quick Setup and Settings
- [x] Move drag-and-drop handling into shared modern_ui and vendor/patch egui-baseview for baseview drag-and-drop and Ctrl+V modifier sync
- [x] Update docs/specs/daw-plugin.md and pass all workspace quality gates and tests
- [x] Build release VST3 bundle with xtask

## Out of Scope
- Modifying host-side keyboard shortcut interception in DAWs

## Summary of Changes
- Replaced all 6 synchronous `rfd::FileDialog` calls in `modern_ui/overlays/{mod,setup,settings,browser}.rs` with worker-thread `PendingPick` polling (`ModernUiState::pending_pick`, `overlays::poll_pending_file_pick`), and ensured `nord-plugin/src/editor/draw.rs` triggers `install_saved_in_background()` when firmware loads via async pick/drop.
- Added `crates/nord-gui/src/clipboard.rs` (`arboard`) and mouse-accessible `Paste` buttons + right-click context menus + Enter-to-load in Quick Setup and Settings.
- Added shared `crates/nord-gui/src/modern_ui/drop.rs` (removing duplicate drop handling from `main.rs`) and vendored/patched `vendor/egui-baseview` (`Cargo.toml`, `src/window.rs`) to forward `baseview` drag-and-drop events and sync `KeyboardEvent.modifiers` / `egui::Event::Paste`.
- Updated `docs/specs/daw-plugin.md`, ran `cargo fmt --check`, `cargo clippy`, `nord-gui` / `nord-plugin` / `egui-baseview` tests, `ruff`, `check_tests.py`, `check_fw_derived.py`, and built release VST3/CLAP bundles via `cargo xtask bundle nord-plugin --release`.
