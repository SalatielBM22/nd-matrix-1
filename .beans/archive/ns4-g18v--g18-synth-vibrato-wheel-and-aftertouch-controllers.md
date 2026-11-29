---
# ns4-g18v
title: 'Synth audit G18: Vibrato WHL and A.T. are not wired to the controllers'
status: completed
type: task
priority: normal
created_at: 2026-11-28T21:00:00Z
updated_at: 2026-11-28T21:00:00Z
parent: ns4-lle1
---

## Context
Gap G18 of the fast synth engine audit ([synth-fast-engine-audit](../docs/research/synth-fast-engine-audit.md)): the Vibrato modes WHL (33 layers, 22 programs) and A.T. (17 layers, 10 programs) read `SynthLayer::vibrato_ctrl`, whose only writer was the triple pedal, so the mod wheel and aftertouch never bent the pitch.

## Higher Goal
Make the fast synth engine sound like the firmware on the factory programs that use this parameter, with the LLE (ARM0 + SHARC) as the reference once SY1SY2 and SMP are driven offline (epic `ns4-lle1`).

## Acceptance Criteria
- [x] A test that fails without the change: wheel and aftertouch change the render in WHL / A.T. mode, wheel at rest is bit-identical to vibrato off.
- [x] Engine change with provenance tag on the new scale (ASSUMED, linear in `v / 127`).
- [x] `docs/specs/synth-engine.md` and the audit table updated in the same commit.
- [ ] Hardware confirmation of the wheel to depth map (not available).

## Out of Scope
The vibrato depth and rate scales, the pedal mode, any other gap of the audit.

## Summary of Changes
`engine/vibrato_ctrl.rs` (new, with tests) syncs the wheel or aftertouch to the layers whose mode listens; called once per frame from `render_frame_multi`. Spec row and audit rows updated.
