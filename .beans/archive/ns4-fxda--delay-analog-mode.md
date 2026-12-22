---
# ns4-fxda
title: 'Delay Analog mode: firmware saturation, low-pass and time glide (opt-in)'
status: completed
type: task
priority: normal
created_at: 2026-12-22T17:00:00Z
updated_at: 2026-12-22T17:00:00Z
---

## Context
The engine modelled Analog mode as `tanh(1.15 x)` and an 80 ms slew, both ASSUMED.

## Higher Goal
The native Rust core matches the firmware, with the LLE as oracle.

## Acceptance Criteria
- [x] The words the mode writes captured per engine type
- [x] Shaper table replaced by a fitted law (max error 1.7e-6), no firmware data committed
- [x] Opt-in; default unchanged (`render_hash`)

## Out of Scope
Default flip. The echo time glide of piano and synth units.

## Summary of Changes
- `fx/fw_delay_analog.rs`, `FirmwareFx::delay_analog_fw`, `tools/fx_delay_analog.py`, `docs/research/fx-delay-analog.md`.
