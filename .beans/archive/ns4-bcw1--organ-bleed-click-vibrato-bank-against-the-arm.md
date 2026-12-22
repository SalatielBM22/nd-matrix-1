---
# ns4-bcw1
title: 'Organ: settle vibrato bank, key click and tonewheel bleed against the firmware'
status: completed
type: task
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context
The vibrato/chorus bank, key click (High = +6 dB) and tonewheel bleed carried ASSUMED tags.

## Higher Goal
A native Rust organ that matches the firmware, with firmware emulation as oracle.

## Acceptance Criteria
- [x] Table per item with evidence and error (`docs/research/organ-bleed-click.md`)
- [x] Opt-in only, default render unchanged with a test
- [x] Decisions D500, D503, D504
- [x] What needs real audio is listed

## Out of Scope
B3 Bass, percussion, hardware recordings.

## Summary of Changes
`--b3-wheel-law` (tonewheel leakage and High curve from the user's OS file), vibrato bank tags
upgraded, `tools/arm_b3_wheel_law.py`.
