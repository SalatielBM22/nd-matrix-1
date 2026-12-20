---
# ns4-8krl
title: 'Boxxx kick: oscillator constant ahead of the Ladder24 filter'
status: completed
type: task
priority: high
created_at: 2026-12-20T00:00:00Z
updated_at: 2026-12-20T00:00:00Z
---

## Context
Issue 940: the A:28 Boxxx program misses its kick against the hardware. Dual Gates (PR 946), the host-rate pole (D336) and the oracle corrections (D335) did not restore it.

## Higher Goal
Make the fast synth engine sound like the firmware on the factory programs.

## Acceptance Criteria
- [x] Cause found with evidence: the 0.25 oscillator constant sat after the saturating Ladder24 filter, the oracle has it at the filter input ([boxxx-kick-osc-pre-filter](../docs/research/boxxx-kick-osc-pre-filter.md)).
- [x] Opt-in fix `--synth-osc-pre-filter` with failing-first tests (`synth/tests_osc_pre_filter.rs`, `render_opts.rs`, `sweep_flags.rs`); kick within 2 dB of the hardware kick-over-total on z0UQu, 0.1 dB on the 4K clip.
- [x] D22 guards run: 17 clips fail (mean 3.407 to 3.490, three clips worse by more than 0.3), 384 programs: 66 move, no NaN, no new 0 dBFS; rate independence at 44.1/48/96 kHz tested. Default stays (D340).
- [x] Spec `synth-engine.md`, D340, research note and data JSON written.
- [ ] Owner decision on a default flip once `sci_fi_80s`, `leaky_stabs` and `sweep_12db` are explained.

## Out of Scope
Flipping the default; the oracle 0.03 against simulated 0.17 filter-out peak discrepancy; KB HOLD in the replay metric.

## Summary of Changes
`SynthLayer::fw_osc_pre_filter`, `--synth-osc-pre-filter` (render options and `program_sweep`), tests, D340, spec, research note, data JSON.
