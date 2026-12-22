---
# ns4-cl95
title: 'ARM control laws: swell, MIDI volume and pitch bend (opt-in, D495)'
status: completed
type: task
priority: normal
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context
Several pedal and stick laws in `crates/nord-core/src` were tagged `ASSUMED` although the ARM computes some of them.

## Higher Goal
A native core that matches the firmware, with firmware emulation as oracle.

## Acceptance Criteria
- [x] Candidates listed with what the ARM can and cannot settle
- [x] Swell, `CC7` volume and pitch bend laws opt-in, default render unchanged with a test
- [x] Reproducible check tool and research note
- [x] Decision D495, specs, open questions and roadmap updated

## Out of Scope
Default flips (owner decision), LLE routing, FX wiring, synth knob maps, B3 Bass, organ vibrato, click and bleed.

## Summary of Changes
`engine/control_laws.rs`, three `--firmware-*-law` flags, `tools/arm_control_laws.py`, [arm-control-laws](../docs/research/arm-control-laws.md). Half pedal band, output trim, Program Levels range, Aux KB curve and the `CC11` consumer stay open.
