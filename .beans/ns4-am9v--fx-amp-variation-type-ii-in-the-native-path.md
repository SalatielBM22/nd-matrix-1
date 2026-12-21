---
# ns4-am9v
title: 'FX: Amp VARIATION (Twin, JC, Small Type II) in the native path'
status: todo
type: task
priority: normal
created_at: 2026-12-21T00:00:00Z
updated_at: 2026-12-21T00:00:00Z
---

## Context
Manual p.51: each Amp model has a VARIATION (Twin: less treble boost and other mids; JC: less treble; Small: an even smaller amp). `LayerFxChain::amp_variation` (`fx/mod.rs`) is stored but "not yet modelled, ASSUMED no DSP difference". The firmware amp types (`kAmpTypeNew` 1..6, [fx-type-map](../docs/research/fx-type-map.md) s8) are opt-in only. See [manual-v16x-crosscheck](../docs/research/manual-v16x-crosscheck.md) D2, OQ75.

## Higher Goal
Programs that store a Type II amp sound different from Type I in the default render, as on the instrument.

## Acceptance Criteria
- [ ] Settle in OQ75 whether the default path uses the firmware words or a native voicing
- [ ] Variation changes the response in the direction the manual names (less treble for Twin and JC)
- [ ] Test per model: Type II has less high-band energy than Type I on the same input; variation off unchanged
- [ ] Provenance tags and `docs/specs/effects-and-routing.md` updated

## Out of Scope
Cabinet impulse response work, amp types 7..9.
