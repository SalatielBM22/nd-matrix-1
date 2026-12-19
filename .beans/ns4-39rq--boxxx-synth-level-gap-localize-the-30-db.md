---
# ns4-39rq
title: 'Boxxx synth level gap: localize the 30 dB'
status: completed
type: task
created_at: 2026-12-18T18:40:45Z
updated_at: 2026-12-18T18:40:45Z
---

**Context** Boxxx (A:28) and Dual Gates synth layers are 14 to 30 dB under the hardware (PR 943). **Higher Goal** find a code defect or say what recording settles it. **Acceptance Criteria** - [x] read layer law, bus, envelope, filter env, gate - [x] decomposition per default-on path - [x] research note and data - [x] no default changed (D22). **Out of Scope** changing a default or law. **Summary of Changes** docs/research/boxxx-synth-level-decomposition.md and data JSON: no defect in layer law or bus; gap sits in the stage oscillator P row (+13.5 dB) and Ladder24 law (+16.3 dB) at a 35 Hz knob; hardware recording of layer A alone requested.


## Update 2026-12-18

- [x] Found a defect: the Ladder24 law path ignores the host sample rate (cutoff `fs / 2F` of the panel, 14.7 dB at 48 vs 96 kHz). Opt-in fix `--synth-ladder-rate` (D336), tests in `tests_fw_ladder_law.rs`, spec s4.1 and decision proposed; default unchanged (D22).
- Open: owner decision on the flip (`synth_leaky` 1.28 to 2.21), the stage oscillator row (7.6 dB), the last 15 dB (layers B and C, real velocities).
