---
# ns4-fnfw
title: ND Matrix 1 Modern Responsive VST UI + Per-App Audio Device (#739)
status: completed
type: feature
priority: normal
created_at: 2026-11-29T00:52:34Z
updated_at: 2026-11-29T01:17:59Z
---

## Context
Replace the hardware-clone default front panel with an original, modern, responsive pro-VST UI (**ND Matrix 1**) based on the approved HTML mockup (docs/mockups/modern-vst-ui.html), and implement independent Audio Output Device selection (#739).

## Higher Goal
Deliver a clean, legally distinct, Serum 2 / Kontakt-inspired studio interface with full control parity, responsive Inline/2x2/Tabs layout, ergonomic Pitch/Mod/XY controls, in-window Preset Browser & Save/Create/Favorites, 10-section Settings sidebar, First-Run Quick Setup Wizard, black M1 app icon, and independent Audio Output Device selection (#739) without breaking any existing hardware-panel tests.

## Acceptance Criteria
- [ ] Modern dark VST theme & custom widgets (arc knobs, vertical faders, harmonic drawbars, live synth scope, Comp GR meter, Reverb 3x2 grid) in crates/nord-gui/src/modern_ui/
- [ ] Responsive 4-bay console (Auto / Inline / 2x2 Stack / Tabs) + collapsible Expression footer (Wheels + 2D XY Pad + 4-zone Keybed)
- [ ] In-window Preset Browser (search, Favorites, Banks/Categories/List/Inspector) + Save/Create/Init Preset modal
- [ ] In-window 10-section Settings sidebar + First-Run Quick Setup Wizard (auto-opens when firmware not configured)
- [ ] Per-app CPAL Audio Output Device selector + Rescan (#739) in audio_devices.rs, Settings -> Audio, and Quick Setup
- [ ] ND Matrix 1 window title & M1 window icon; existing classic panel & tests remain green
- [ ] Every new Rust file has unit tests; cargo fmt, clippy, cargo test, ruff, pytest, check_tests.py all pass

## Out of Scope
- Removing the legacy hardware panel module (kept intact so existing hardware parity & screenshot tests remain green)
