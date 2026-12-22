---
# ns4-fxmc
title: 'A-PAN and TREM follow the Master Clock in the firmware routine (opt-in)'
status: completed
type: task
priority: normal
created_at: 2026-12-22T15:00:00Z
updated_at: 2026-12-22T15:00:00Z
---

## Context
Three factory programs have A-PAN or TREM with MST CLK; they ran free at the stored rate.

## Higher Goal
The native Rust core matches the firmware, with the LLE as oracle.

## Acceptance Criteria
- [x] ARM words under MST CLK captured; `N(v)` checked on all 128 values
- [x] Ports with an external position match the `sharc-fx` oracle
- [x] Opt-in; default unchanged (`render_hash`)

## Out of Scope
Default flip. WAH under the clock. The clock word's zero point.

## Summary of Changes
- `fx/mod1_clock.rs`, `FirmwareFx::mod1_clock`, `tools/fx_mod1_clock.py`, `docs/research/fx-mod-types.md` s7.3.
