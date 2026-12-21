---
# ns4-slgn
title: Pin the native synth layer gain and pan against the LLE FX1 law
status: completed
type: task
priority: normal
created_at: 2026-12-21T00:00:00Z
updated_at: 2026-12-21T00:00:00Z
parent: ns4-lle1
---

## Context
PR #982 found the firmware synth layer gain is FX1 with `(v/127)^2` and no layer pan, with a 16.4 dB FX1 unity gain. The native core already squares the fader (D87).

## Higher Goal
Make the native core match the firmware with the LLE as oracle (epic `ns4-lle1`).

## Acceptance Criteria
- [x] Tests pin the ratios 0.27831 (v=67) and 0.03875 (v=25) and the absence of layer pan
- [x] Note [synth-layer-gain-native-vs-lle](../docs/research/synth-layer-gain-native-vs-lle.md) locates the 16.4 dB (no native counterpart, none needed) with tags
- [ ] `synth_validate` 17-clip guard confirmed locally (not run here; no render changed)

## Out of Scope
Any default change, new render option, or promoting a constant (needs D22/D136 and owner approval).

## Summary of Changes
Two unit tests, one research note, one spec line. No behaviour change, no decision number.
