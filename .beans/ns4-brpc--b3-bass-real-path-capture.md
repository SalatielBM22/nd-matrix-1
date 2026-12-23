---
# ns4-brpc
title: 'B3 Bass: recapture the key tables on the real note-on path'
status: completed
type: task
priority: normal
created_at: 2026-12-22T23:00:00Z
updated_at: 2026-12-22T23:00:00Z
---

## Context
The Bass tables of the opt-in stage come from record drawbar items that a real B3 Bass note-on does not call (OQ90, organ-keydown-gain s6, s7).

## Higher Goal
The opt-in Bass stage plays what the instrument's ARM writes.

## Acceptance Criteria
- [x] Partials of every key 24..108 and the level parts of all drawbar positions, from the real path
- [x] Linearity in the level and additivity of chords measured
- [x] Comparison with the stage's generator weight table

## Out of Scope
Porting the stage: needs the voice allocator and the key-up records of the real path.

## Summary of Changes
`tools/arm_bass_real_capture.py`, `bass-real-keys.csv`, `bass-real-levels.csv`, research `organ-bass-real-path.md`, roadmap, spec.
