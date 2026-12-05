---
# ns4-pb5e
title: 'SMP stroke to DAC level against --firmware-piano-bus: no flip (D280)'
status: completed
type: task
created_at: 2026-12-05T10:00:00Z
updated_at: 2026-12-05T19:00:00Z
---

## Context
`--firmware-piano-bus` (0.5, 0.83 dB under the legacy 0.55) rests on an ASSUMED receiver convention (OQ20). The owner asked for the end-to-end SMP stroke to DAC word level on the firmware against the native core, and a flip if it matched within a stated tolerance.

## Higher Goal
Promote firmware-verified piano behaviour to defaults only where the evidence supports it.

## Acceptance Criteria
- [x] End-to-end path stated from the verified stages: `0.7464 (y / 8192) g` of `2^31` (`docs/research/piano-bus-scale-end-to-end.md`)
- [x] Deterministic test of the native scales against it (`piano/bus_gap.rs`): legacy -2.65 dB, bus 0.5 -3.48 dB, chain 0.00 dB
- [x] Tolerance 1 dB not met by the bus scale: no flip; D280, OQ20, ROADMAP, spec, flag audit updated
- [ ] One co-simulated SMP + FX run (needs the LLE joint model; not done)

## Out of Scope
`--firmware-piano-chain`, `--piano-slew-fw` (D72, D79), pedals.

## Summary of Changes
See the PR for D280.
