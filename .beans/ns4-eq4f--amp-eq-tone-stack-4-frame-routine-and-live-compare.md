---
# ns4-eq4f
title: 'Amp EQ tone stack: 4-frame routine and live oracle compare'
status: completed
type: task
priority: normal
created_at: 2026-12-22T15:00:00Z
updated_at: 2026-12-22T15:00:00Z
---

## Context
The D158 compare did not run the Amp EQ live: the port ran a 2-frame routine and the live pass is 4 frames.

## Higher Goal
The native Rust core matches the firmware, with the LLE as oracle.

## Acceptance Criteria
- [x] Both tone stack routines compared live with the FX chip oracle
- [x] Unit installs of each routine read from the ARM boot scripts
- [x] Port opt-in; default unchanged (`render_hash`)

## Out of Scope
Default flip. Wiring the synth unit's words at `2 F`.

## Summary of Changes
- `FirmwareFx::eq_unit_calls`, `--eq-unit-calls`, `LayerFxChain::eq_frames`, `fx/fw_eq_stack.rs`.
- `eq` family in `fx_live_native`, `fx_live_install` and `tools/fx_vs_oracle.py`; `tools/fx_tone_rows.py`.
- `docs/research/fx-eq-words.md` s8, `fx-vs-oracle.md` 3.5.
