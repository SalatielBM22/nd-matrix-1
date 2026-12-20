---
# ns4-pb69
title: 'Modern UI: piano and sample loads follow the focused layer (#969)'
status: completed
type: bug
created_at: 2026-12-20T00:00:00Z
updated_at: 2026-12-20T00:00:00Z
---

## Context
Issue #969: with Piano A and B on, picking a piano preset in the Modern UI only changed Piano A. The browser and file drop use `BackupLibraryState::piano_slot_b` / `synth_layer_idx`, which only the classic panel set (from its own focus), so the Modern UI always loaded layer A.

## Higher Goal
A preset or sample picked in the Modern UI goes to the layer in focus (manual p.18, p.27).

## Acceptance Criteria
- [x] Browser picks and file drops point `piano_slot_b` and `synth_layer_idx` at the Modern UI focus (`layer_ops::sync_load_targets`, test `load_targets_follow_the_focused_layers`).
- [x] fmt, clippy `-D warnings` and `cargo test -p nord-gui` pass.

## Out of Scope
Piano type, timbre and touch per layer (own session), #967, #968.

## Summary of Changes
`modern_ui/layer_ops.rs` (helper and test), `overlays/browser.rs` and `drop.rs` call it before loading.
