---
# ns4-sc6a
title: 'Modern VST UI PR #4: Modular file split + Cross-platform M1 App Icons (Win/macOS/Linux)'
status: completed
type: feature
created_at: 2026-11-29T03:08:38Z
updated_at: 2026-11-29T03:23:00Z
---

## Context
Stacked PR #4 on top of `modern_vst_ui_persistence_and_plugin` (PR #745). Addresses two follow-up requests:
1. Avoid oversized Rust UI source files (`bays.rs` at 1,823 lines and `overlays.rs` at 1,101 lines) by splitting them into small, single-responsibility submodules.
2. Fix the ND Matrix 1 app icon across all platforms (Windows Start Menu/Desktop/Installer/Uninstall was showing the generic blue-window placeholder icon, macOS `.app` lacked `.icns`/`CFBundleIconFile`, and Linux still shipped the legacy red SVG).

## Higher Goal
Keep the modern UI codebase modular and maintainable while delivering a crisp, consistent black `M1` gradient app icon across Windows, macOS, and Linux installers and launchers without adding external crate or Python dependencies.

## Acceptance Criteria
- [x] Split `crates/nord-gui/src/modern_ui/bays.rs` into `bays/{mod.rs, organ.rs, piano.rs, synth.rs, effects.rs}` with unit tests per module.
- [x] Split `crates/nord-gui/src/modern_ui/overlays.rs` into `overlays/{mod.rs, browser.rs, save.rs, settings.rs, setup.rs}` with unit tests per module.
- [x] Add pure-stdlib `tools/release_icons.py` generating SVG, PNG, Windows multi-size `.ico`, and macOS `.icns` for the black `M1` gradient icon, with unit tests in `tools/tests/test_release_icons.py`.
- [x] Wire `.ico` into Windows Inno Setup (`SetupIconFile`, `UninstallDisplayIcon`, `[Files]`, and Start Menu + Desktop `[Icons]` `IconFilename`), `.icns` + `CFBundleIconFile` into macOS `ND Matrix 1.app`, and new `M1` `.svg` into Linux `.deb` and `.AppImage`.
- [x] `cargo fmt`, `cargo clippy --workspace --all-targets --all-features -- -D warnings`, `cargo test -p nord-gui --lib modern_ui` (20/20), `uv run ruff`, `python tools/check_tests.py`, `python tools/check_fw_derived.py`, and `python tools/check_dco.py` all pass.

## Out of Scope
- Embedding a `.rc` resource directly into `nd-matrix-1.exe` via `winres` (avoided to keep zero new crate dependencies and license checks green; Windows shortcuts, installer, uninstall entry, and runtime window/taskbar all use the M1 icon).

## Summary of Changes
- Replaced `crates/nord-gui/src/modern_ui/bays.rs` with `bays/{mod.rs, organ.rs, piano.rs, synth.rs, effects.rs}`.
- Replaced `crates/nord-gui/src/modern_ui/overlays.rs` with `overlays/{mod.rs, browser.rs, save.rs, settings.rs, setup.rs}`.
- Added `tools/release_icons.py` + `tools/tests/test_release_icons.py` and wired all 3 OS icon formats into `tools/release_installers.py` + `tools/tests/test_release_installers.py`.
