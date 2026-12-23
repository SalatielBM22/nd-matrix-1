---
# ns4-sbc1
title: 'Sample voice on layers B and C: native against the LLE'
status: completed
type: task
priority: normal
created_at: 2026-12-21T12:00:00Z
updated_at: 2026-12-23T02:00:00Z
parent: ns4-lle1
---

## Context
Layers B and C with a Sample oscillator are audible in the LLE only through SY frame words 2..5 (`NS4_LLE_SY_LAYERS=1`, D310). The native core renders them with the same `SynthLayer` and mix law as layer A. No in-repo measurement compares a native B/C sample level with the LLE.

## Higher Goal
Make the native core match the firmware on every factory program, with the LLE as oracle (epic `ns4-lle1`).

## Acceptance Criteria
- [x] Native A/B/C path mapped and the differing points listed ([sample-layers-bc-lle-vs-core](../../docs/research/sample-layers-bc-lle-vs-core.md)).
- [x] Unit tests pin that B and C render bit-identical to A and follow `(v/127)^2` (`engine/tests_sample_layers.rs`).
- [x] Measurement plan written with exact commands (note s4), OQ75 added.
- [x] LLE side measured for the 41 `sample_bc` programs with the stand-in sample (ns4-syl1, D400); code-read rows retagged ASSUMED.
- [x] Local session: run the plan with the program's own sample on A, B, C; offset equal within 1 dB, or add an opt-in per-layer constant and a decision.

Update 2026-12-22: own-sample runs done; a lone B or C voice in the LLE takes layer A's fader (note s5). Cause: the ARM sends `rec+0x33` = 2 x rank among enabled layers (s5.1). Correction (s5.5): that is the `NS4_LLE_SY_LAYERS` route; the SY frame feeds the synth cores (lle-fx-routing s5). Open: trace B and C through the synth cores; hardware fader check.

## Out of Scope
Real-time, piano layer B, any default audio change.

## Summary of Changes
Research note, OQ75, ROADMAP line, three engine tests. Own-sample LLE runs (note s5, s6) show no per-layer offset; native A, B and C are bit-identical over all 213 factory Sample layers (s7, `tests/real_bank_sample_layers.rs`). No switch and no audio change. The keyboard's layer routing stays in OQ75.
