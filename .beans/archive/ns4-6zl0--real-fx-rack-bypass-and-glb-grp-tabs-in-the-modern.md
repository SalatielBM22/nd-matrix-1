---
# ns4-6zl0
title: Real FX rack bypass and Glb / Grp tabs in the modern Effects bay
status: completed
type: task
priority: normal
created_at: 2026-12-18T05:26:06Z
updated_at: 2026-12-22T19:06:37Z
---

## Context
PR #932 left the modern Effects power button as Delay off + Reverb 0 and the Glb / Grp P / Grp S tabs without GROUP / GLOBAL.

## Higher Goal
The modern bay controls reach the engine and the host like the hardware racks.

## Acceptance Criteria
- [x] LayerFxChain::bypass passes dry, keeps state, fades 5 ms, bit-identical when off
- [x] Host param fxx_rack_on_1..7 (snapshot additive), FxFlag::RackOn, standalone + plugin wiring, read-back
- [x] Glb / Grp P / Grp S tabs turn GLOBAL / GROUP on while selected
- [x] Render test: loud Delay + Reverb dry when off, back when on
- [x] Checks before pushing green

## Out of Scope
Layer-less SetFx* writing all 7 layers (proposal in the PR); read-back of Scene II / Split / Scanner of other layers.

## Summary of Changes
See D324.

Reconciled 2026-12-22 against origin/main: LayerFxChain::bypass passes dry and freezes effect state (crates/nord-core/src/fx/tests_bypass.rs). Rack power is a host parameter and the Glb / Grp tabs drive GLOBAL and GROUP (D324). PR 938 merged with green checks.

Note: The tab to mode mapping is tagged ASSUMED in D324.
