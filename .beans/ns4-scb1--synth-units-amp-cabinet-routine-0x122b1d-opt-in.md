---
# ns4-scb1
title: Synth units' amp cabinet (routine 0x122B1D), opt-in
status: completed
type: task
priority: normal
created_at: 2026-12-23T00:00:00Z
updated_at: 2026-12-23T00:00:00Z
---

## Context
The synth FX units install cabinet routine `0x122B1D` at `2F` with their own words. The engine ran the organ unit's measured cabinet on synth layers (ASSUMED, [fx-amp-pno-lane](../docs/research/fx-amp-pno-lane.md) s3). The task also named the JC and Small cabinets and the Leslie rotor: both were already ported.

## Higher Goal
The native core matches the firmware, with the LLE as oracle.

## Acceptance Criteria
- [x] The routine's equation verified against `sharc-fx` for the six amp types (`tools/fx_synth_cabinet.py verify`).
- [x] Words read from the user's OS update file at run time (D128), v1.66 and v1.68.
- [x] Opt-in `--fx-synth-cab`; default audio bit identical.
- [x] Unit tests, spec s4.0e, research note, decision, ROADMAP.

## Out of Scope
Making it the default (D22: about 6 dB louder); delay, level, B3 Bass, synth and sample layers; the Leslie ring behaviour.

## Summary of Changes
`fx/fw_synth_cab.rs`, `fx/fw_synth_cab_data.rs`, `render_opts_synth_cab.rs`, `FirmwareFx::synth_cab`, `sharc-fx --pre / --fir-accel`, `tools/fx_synth_cabinet.py`, [fx-synth-cabinet](../docs/research/fx-synth-cabinet.md), [D1248](../docs/decisions/D1248-synth-units-amp-cabinet-is-ported-opt-in.md), PR #1248.
