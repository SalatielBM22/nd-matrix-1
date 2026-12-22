---
# ns4-vxvt
title: Vox vibrato type from the program
status: completed
type: task
priority: normal
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context
Organ `ASSUMED` tags the firmware can answer. The decoder read only the B3 vibrato type, so a Vox layer took its depth from it.

## Higher Goal
The native core matches the firmware.

## Acceptance Criteria
- [x] Vox and Farfisa type bits proven by firmware recall (`tools/arm_vibrato_types.py`)
- [x] Opt-in `--vox-vibrato-program on`, default unchanged and tested
- [x] Answered `ASSUMED` tags updated
- [x] Opt-in `--vox-key-queue on`: Vox key weights in the firmware queue order

## Out of Scope
Farfisa type order and depths; changing the default.

## Summary of Changes
D1089, `engine/vox_vibrato.rs`, `cbin/organ_vibrato_types.rs`, `docs/research/organ-vibrato-types.md`, `organ/vox_queue.rs`, `docs/research/organ-vox-queue.md`.
