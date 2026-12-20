---
# ns4-87q2
title: LLE synth layer gain, pan and FX path (Boxxx layer A)
status: in-progress
type: task
priority: normal
tags:
    - lle
    - synth
created_at: 2026-12-20T18:03:09Z
updated_at: 2026-12-20T18:03:09Z
---

## Context
D341 made the Boxxx synth voice peak in the LLE, but the level and spectrum were not comparable with the oracle and the hardware because of an assumed missing layer gain, pan and FX send.

## Higher Goal
LLE parity of the synth layers with the native core and the hardware, so the LLE can serve as oracle for Boxxx (A:28).

## Acceptance Criteria
- [x] Find where layer gain, pan and FX send are applied and what the harness lacks (research note, addresses, reproduce commands)
- [x] Implement what is missing behind opt-in flags with tests (unrouted-write dump, `tools/lle_layer_probe.py`; no gain or pan stand-in needed)
- [x] Compare layer A level and spectrum LLE vs native vs hardware clip with a reproducible command, report what matches and what does not
- [x] Tag constants, update spec, ROADMAP, decision D343 (renumber on merge)
- [ ] Find what makes the ARM send the program cutoff and envelope words (follow-up)

## Out of Scope
Native core changes, default render changes, a cutoff or envelope word stand-in.

## Summary of Changes
Layer gain VERIFIED as firmware FX1; no layer pan in the program record; the program cutoff and envelope words never reach any DSP chip in the harness (message dumps identical for cutoff 35 Hz and 2.5 kHz, one injected word makes the output 97.7 % sub 60 Hz). `--dump-msgs` writes `unrouted-CHIP-coreK.msgs`; `tools/lle_layer_probe.py`; docs/research/lle-synth-layer-gain-path.md.
