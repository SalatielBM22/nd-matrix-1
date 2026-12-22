---
# ns4-fxrt
title: 'Amp EQ and compressor at the DSP frame rate (opt-in)'
status: completed
type: task
priority: normal
created_at: 2026-12-22T13:00:00Z
updated_at: 2026-12-22T13:00:00Z
---

## Context
The firmware Amp EQ and compressor ran once per 48 kHz host frame; the chip runs them once per DSP frame (43,402.34 Hz).

## Higher Goal
The native Rust core matches the firmware, with the LLE as oracle.

## Acceptance Criteria
- [x] Opt-in runs both stages at the frame rate; default unchanged (`render_hash`)
- [x] Test against the oracle-exact stages clocked at the frame rate

## Out of Scope
Default flip. Mod 1 and Mod 2 stages.

## Summary of Changes
- `FirmwareFx::eq_comp_rate`, `--fx-eq-comp-rate`, `fx/amp_tone.rs` (EQ and compressor moved out of `amp_eq.rs`).
