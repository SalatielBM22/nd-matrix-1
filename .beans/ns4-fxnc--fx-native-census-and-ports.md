---
# ns4-fxnc
title: 'FX still native or ASSUMED: census by factory programs, then opt-in ports'
status: in-progress
type: task
priority: normal
created_at: 2026-12-22T12:00:00Z
updated_at: 2026-12-22T12:00:00Z
---

## Context
`crates/nord-core/src/fx` still renders some FX with a native approximation or an `ASSUMED` value instead of the firmware routine.

## Higher Goal
The native Rust core matches the firmware, with the LLE as oracle.

## Acceptance Criteria
- [x] List of the remaining units and types with factory program counts ([fx-native-census](../docs/research/fx-native-census.md))
- [ ] Amp EQ and compressor at the DSP frame rate, opt-in
- [ ] Drive stage with the amp model off, LP24, HP24 and To Rotary, opt-in

## Out of Scope
Multi-tap and piano reverb comparisons. Default flips.

## Summary of Changes
- `fx_usage_census` (`nord-tools`) counts FX features over the factory bank; counts in `docs/research/data/fx-usage-census.csv`.
