---
# ns4-pl7a
title: 'Piano layer level law (v/127)^2 is the default (D281)'
status: completed
type: task
created_at: 2026-12-05T10:00:00Z
updated_at: 2026-12-05T18:00:00Z
---

## Context
`--firmware-piano-layer-law` (D26, D29) was VERIFIED at the handler `0xC011A7A4` but opt-in because the stored word's path to the DSP gains was not traced and the engine default per layer was not compared end to end (D22).

## Higher Goal
Make the verified firmware behaviours the defaults, each with an opt-out flag.

## Acceptance Criteria
- [x] The real sender `0xC023195C` runs on the real mixer: 40 of 40 words equal `(v / 127)^2` times the scale cell (`tools/arm_piano_layer_chain.py`, `docs/research/piano-layer-law-chain.md`)
- [x] Failing-first test: default engine ratio at level 64 / 127 was 0.5039, firmware 0.2540 (`piano/layer_chain.rs`)
- [x] `firmware_layer_law` defaults to true; `--legacy-piano-layer-law` and `--legacy-all` opt out; GUI Piano preset copies the flag
- [x] `golden_render` engine segment re-recorded (peak -0.82 dB, RMS -0.43 dB; other segments unchanged)
- [x] D281 (Decided by owner), spec, OQ20, ROADMAP, flag audit, gui-testing updated

## Out of Scope
The 2.5 scale cell with Reverb GLOBAL on; `--firmware-piano-chain` and `--piano-slew-fw` (D72, D79); pedals.

## Summary of Changes
See the PR for D281.
