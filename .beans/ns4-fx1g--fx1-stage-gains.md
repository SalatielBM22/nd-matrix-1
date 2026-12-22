---
# ns4-fx1g
title: 'FX1 stage gains: per-bus words, the 0.811 factor, same-program census'
status: completed
type: task
priority: normal
created_at: 2026-12-21T00:00:00Z
updated_at: 2026-12-21T00:00:00Z
parent: ns4-lle1
---

## Context
FX1 had a measured gain 0.1513, an ASSUMED factor 0.811 over the master word and a census with SD 10.2 dB.

## Higher Goal
Close the absolute level chain from the engine output to the DAC.

## Acceptance Criteria
- [x] Every digital stage up to the DAC listed with dB and evidence ([fx1-stage-gains](../docs/research/fx1-stage-gains.md))
- [x] 0.811 resolved and retagged in `level_chain.rs`
- [x] Same-program FX1-out census for synth and organ; piano by injection
- [x] Share of the organ-piano spread per stage stated

## Out of Scope
Layer-gain work of the parallel session, native default changes, hardware clips (OQ86).

## Summary of Changes
`tools/fx1_bus_gains.py`, `tools/lle_fx1_census.py`, research note, data CSV, `level_chain.rs` retag, D475, OQ86. No render change.
