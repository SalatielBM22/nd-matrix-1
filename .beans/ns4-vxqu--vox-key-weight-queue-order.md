---
# ns4-vxqu
title: Vox key weights in the firmware queue order
status: completed
type: task
priority: normal
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context
The Vox onset delays of the slots outside the default program were ASSUMED.

## Higher Goal
The native core matches the firmware.

## Acceptance Criteria
- [x] Order and ticks verified on all 127 drawbar group combinations (`tools/arm_vox_queue.py`)
- [x] Opt-in `--vox-key-queue on`, default unchanged and tested

## Out of Scope
The free-running drain phase; changing the default.

## Summary of Changes
D1104, `organ/vox_queue.rs`, `docs/research/organ-vox-queue.md`.
