---
# ns4-mfx3
title: 'Modulation FX gaps: CHOR 5 null, PUMP clock at several tempos, Mod 1 laws guard'
status: in-progress
type: task
priority: normal
created_at: 2026-12-21T01:00:00Z
updated_at: 2026-12-23T00:00:00Z
parent: ns4-lle1
---

## Context
Three modulation-FX gaps that the firmware and the LLE can answer (audio-remaining row 6, D133, D316, D353, D314): CHOR type 5 nulled to -90 dB against the oracle; the PUMP rate at other tempos was only a formula; the Mod 1 laws (`--mod-fx-laws`) had no D22 / D136 guard run.

## Higher Goal
Make the native core match the firmware (offline fidelity), with the LLE and the SHARC oracle as the reference.

## Acceptance Criteria
- [x] CHOR 5: cause found with an oracle state dump (f32 against 40-bit registers), fixed behind `--chorus-ext40` with a failing-first test, null -89.5 to -156.7 dB (D365, [fx-chor5-ext40](../docs/research/fx-chor5-ext40.md)).
- [x] PUMP clock: oracle rate at 60 / 90 / 126 / 150 / 200 BPM equals native `--pump-clock-law` to 0.02 %, 2.1000 Hz at 126 BPM (D366, [pump-clock-oracle](../docs/research/pump-clock-oracle.md)).
- [ ] PUMP clock: panel tempo edit on the ARM (does `0xC023D7B4` run again, does the ARM write `DM(0xB0164)`): needs the ARM harness, not run in the cloud.
- [x] Mod 1 laws: 384-program health guard run with the flags on (D367, [mod-fx-laws-guard](../docs/research/mod-fx-laws-guard.md)), flip proposed, not made.
- [ ] Mod 1 laws: ranked program score (needs LLE captures). 2026-12-23: the 17-clip mean ran and the owner approved the default (D380, #1025, [mod-fx-laws-default-flip](../docs/research/mod-fx-laws-default-flip.md)); D380 did not wait for this score.
- [x] Docs (specs, ROADMAP, OPEN-QUESTIONS, research) and tests in the same change.

## Out of Scope
Flipping any default; 40-bit twins of the other `fw_pe` ports; ARM tempo-edit capture.

## Summary of Changes
`fx/fw_pe40.rs`, `fx/fw_chorus5x.rs` (opt-in 40-bit CHOR variation), `sharc-fxlive --script`, `tools/fx_pump_clock_oracle.py`, `fx_live_native` and `program_sweep` flags, tests, D365 to D367 and research notes.
