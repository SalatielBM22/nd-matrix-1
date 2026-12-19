---
# ns4-b1e0
title: 'Organ level: default is 12 to 14 dB over the firmware lane, 3 dB under the B3 clip'
status: completed
type: task
priority: normal
created_at: 2026-12-18T22:05:13Z
updated_at: 2026-12-18T22:05:30Z
parent: ns4-4qrk
---

**Context**: firmware-parity-audit s3.2 and organ-level-per-engine: --organ-level chain moves 23 of 44 organ programs by a median -6.8 dB; B3 clip RMS default -2.8, chain -13.4 dB; Farfisa ignores the level law.

**Higher Goal**: an organ bus level with a verified term between the lane and the clip.

**Acceptance Criteria**
- [x] Narrow the term between the PNO lane and the hardware output: it is not one common gain (organ and piano lanes sit on opposite sides of their clips); the stage itself (FX core 2 input, OQ24) is still not traced and stays open there
- [x] Farfisa bus path takes the organ level law or the reason is recorded (recorded: the Farfisa clip is -0.8 dB from the default, the law would drop it 11 dB; why the law does not reach the bus is untraced, follow-up 4 of the note)
- [x] Decision recorded (D329); the B3 Leslie shape gain (-4.4 score) kept in view: `chain` brings it with a 10 dB level loss the clips contradict

**Out of Scope**: tone-source flips.

## Summary of Changes

- `tools/organ_level_guard.py` (+ `tools/tests/test_organ_level_guard.py`): the D22 regression guard for an organ level candidate (score rule, level rule, same-video organ minus piano balance).
- `crates/nord-core/src/organ/level_velocity_tests.rs`: the default organ level ignores the velocity on all five models (firmware VERIFIED negative).
- `docs/research/organ-level-hardware-balance.md`, `docs/research/data/organ-level-hw-guard.json`, D329, `docs/specs/organ-engine.md` s3.1.9, OQ24.
- Result: no default change. `chain` and `legacy` fail the guard on ten organ clips of two videos; 0 of 384 programs move.
