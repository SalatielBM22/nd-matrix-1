---
# ns4-kup1
title: Resolve the assumed piano key-up level law from the ARM
status: completed
type: task
priority: normal
created_at: 2026-12-22T06:00:00Z
updated_at: 2026-12-22T06:00:00Z
---

## Context
`release_sample_level` interpolated between velocities 100 and 127 (ASSUMED).

## Higher Goal
Resolve the ASSUMED tags of the piano and engine code that the firmware can answer.

## Acceptance Criteria
- [x] Law measured on the ARM and matched on five sounds
- [x] Opt-in only, default unchanged, tests
- [x] D1107, research note, spec

## Out of Scope
The other ASSUMED tags (not measured here), the pedal-down key-up placement.

## Summary of Changes
`piano/npno_level/key_up.rs`, `piano.rs`, `tools/arm_piano_keyup.py --velocity`, [piano-release-level](../../docs/research/piano-release-level.md).
