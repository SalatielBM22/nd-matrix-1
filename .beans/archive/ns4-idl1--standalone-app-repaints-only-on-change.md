---
# ns4-idl1
title: Standalone app repaints only on change (idle CPU, issue 691)
status: completed
type: task
created_at: 2026-12-22T00:10:00Z
updated_at: 2026-12-22T00:10:00Z
---

## Context
The standalone app requested a frame every 16 ms even when idle (issue #691, #654).

## Higher Goal
An idle UI costs next to no CPU, with no added input latency and no stale meters.

## Acceptance Criteria
- [x] Frames only on input, changes from other threads, scheduled expiries or a 1 s heartbeat
- [x] Unit tests for the change detector, the watcher and the toast expiry
- [x] Input, key highlight and unmap / map checked by screenshot under Xvfb
- [x] Before / after per-thread CPU recorded (D462)

## Out of Scope
The plugin editor, DSP, audio-thread timing. Windows, macOS, GPU measurements.

## Summary of Changes
`nord-gui/src/idle_repaint.rs` (watcher and next-wake rule), used by `main.rs`; toast schedules its own expiry. Idle CPU under Xvfb/llvmpipe: 280 % to 14.5 % of one core with the setup wizard open, 265 % to 10.7 % on the main screen.
