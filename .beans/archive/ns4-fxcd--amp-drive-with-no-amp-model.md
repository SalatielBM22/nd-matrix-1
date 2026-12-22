---
# ns4-fxcd
title: 'Amp drive with no amp model: firmware routine 0x12500A (opt-in)'
status: completed
type: task
priority: normal
created_at: 2026-12-22T14:00:00Z
updated_at: 2026-12-22T14:00:00Z
---

## Context
With the amp off, `LP24` or `HP24` the engine drove the signal with `tanh`; the chip runs `0x12500A`.

## Higher Goal
The native Rust core matches the firmware, with the LLE as oracle.

## Acceptance Criteria
- [x] Routine ported and matched against the `sharc-fx` oracle
- [x] Opt-in; default unchanged (`render_hash`)

## Out of Scope
Default flip. Organ `To Rotary`. The FX bus scale.

## Summary of Changes
- `fx/fw_clean_drive.rs`, `fx/fw_clean_drive_stage.rs`, `FirmwareFx::clean_drive`, `tools/fx_clean_drive.py`, `docs/research/fx-clean-drive.md`.
