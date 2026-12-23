---
# ns4-fwr2
title: Complete the opt-in firmware FX routing (SY frame, SMP unit, FX core 2)
status: completed
type: task
priority: normal
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context
The firmware routing of #1056 left samples silent, showed no ORG audio, kept an ASSUMED piano port and never exercised FX core 2.

## Higher Goal
An LLE reference for full sound with effects, to compare native effects against.

## Acceptance Criteria
- [x] Find the consumer of the SY frame and wire it (three synth cores).
- [x] Explain the missing ORG audio on Organ Pipe Mix (no organ layer on; ORG cores are synth voice cores above 16 voices).
- [x] Replace the assumed piano port under the firmware routing with the descriptor split.
- [ ] Exercise FX core 2 with real audio. Not achieved: zero in every run, also with copied input.
- [x] Why ungated audio gets no program reverb: reported as far as measured. Later answered for the organ: its reverb runs on PNO core 1 ([lle-fx-routing](../docs/research/lle-fx-routing.md) section 8).
- [ ] Frames per FX pass (OQ89). Still open, evidence added.
- [x] Default wiring digests unchanged.

## Out of Scope
- Changing default audio output.
- Comparing native and LLE effects.

## Summary of Changes
- `crates/nord-lle/src/fw_route/`: `sy.rs`, `smp.rs`, `levels.rs`; the `smp -> fx1` route is dropped from this wiring.
- `crates/nord-sharc/src/runner/`: opt-in SMP unit tap and `SMP_UNIT_PORT`.
- D1106, [lle-fx-routing](../docs/research/lle-fx-routing.md), [lle-engine](../docs/specs/lle-engine.md).
