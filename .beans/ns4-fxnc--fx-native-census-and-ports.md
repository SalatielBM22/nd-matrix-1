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
- [x] Amp EQ and compressor at the DSP frame rate, opt-in (D1140)
- [x] Drive stage with the amp model off, LP24 and HP24, opt-in (D1145)
- [x] Organ `To Rotary` drive under `clean_drive` (D1174)
- [x] Delay line level ratio and storage (D1173)
- [ ] Delay feedback effects, analog mode
- [x] Spring reverb colour, opt-in
- [x] A-PAN / TREM with Master Clock, opt-in (ns4-fxmc)

## Out of Scope
Multi-tap and piano reverb comparisons. Default flips.

## Summary of Changes
- `fx_usage_census` (`nord-tools`) counts FX features over the factory bank; counts in `docs/research/data/fx-usage-census.csv`.
- `FirmwareFx::clean_drive` ports `0x12500A` ([fx-clean-drive](../docs/research/fx-clean-drive.md)).
