---
# ns4-mt68
title: 'Plugin level meter follows the real output (#968)'
status: completed
type: bug
created_at: 2026-12-20T00:10:00Z
updated_at: 2026-12-20T00:10:00Z
---

## Context
Issue #968: in the VST3 plugin the header meter showed a constant level while a note was held, falling only at note off. The plugin never wrote the editor's `AudioMeter`, so `live_peak()` was 0 and the Modern UI drew a stand-in level from `master_volume` whenever a key was down.

## Higher Goal
The meter reflects the actual output level (a decaying piano note shows a falling meter).

## Acceptance Criteria
- [x] `process()` records the peak of the main outputs (`AudioMeter::record_peak`), the editor reads the same meter (`create_with_meter`).
- [x] The held-key stand-in level is gone from the Modern UI meter.
- [x] Tests: `record_peak_follows_the_last_block_and_keeps_the_session_maximum`, plugin process test checks `meter.live_peak()`.
- [x] fmt, clippy `-D warnings`, `cargo test --workspace`-level suites for `nord-gui` and `nord-plugin` pass.

## Out of Scope
Peak hold or ballistics changes, a dB scale, #967, #969.

## Summary of Changes
`audio/meter.rs`, `audio/handle.rs` (`set_meter`), `nord-plugin/src/lib.rs` and `editor/mod.rs`, `modern_ui/mod.rs`, spec `gui-audio.md`.
