---
# ns4-i7ba
title: Modern GUI FX and program commands reach the plugin host
status: in-progress
type: task
created_at: 2026-12-18T01:00:19Z
updated_at: 2026-12-18T01:00:19Z
---

## Context
The VST editor is the modern GUI. Its effects bay sends SetFxMod1/Mod2/Eq/Delay/Reverb, which map_command rejected, so Mod/Delay/EQ/Reverb knobs did nothing in the plugin. TRANSP, LAYER SCENE II, SPLIT and the scanner chips were dropped too, and the FX tab passed its own focus value as a slot.

## Higher Goal
Every control of the modern GUI either reaches the host or is listed UI-only with a reason (test-enforced).

## Acceptance Criteria
- [x] Failing coverage test over the modern GUI sources
- [x] FX, Transpose, Scene II, Split, Scanner mapped
- [x] FX tab slot fixed, host read-back uses it
- [x] Render test: Delay, Drive/EQ, Reverb change Piano A audio
- [x] Per-layer FX bypass (needs host param + engine flag)
- [ ] Host params for Synth Octave and osc-env attack/decay

## Out of Scope
New host parameters (listed in the PR).

## Summary of Changes
See the PR.
