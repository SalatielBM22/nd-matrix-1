---
# ns4-lvc1
title: 'Absolute level chain: where the native core and the LLE diverge between the voice and the host'
status: in-progress
type: task
priority: normal
created_at: 2026-12-21T00:00:00Z
updated_at: 2026-12-21T00:00:00Z
parent: ns4-lle1
---

## Context
The census puts the LLE synth lane 16.7 dB over the native render; FX1 gain is 0.1513 (-16.4 dB). Where does the gap live?

## Higher Goal
Make the native core match the firmware and hardware absolute levels, with the LLE as the oracle.

## Acceptance Criteria
- [x] Stage table core against LLE ([absolute-level-chain](../docs/research/absolute-level-chain.md))
- [x] Stage constants pinned by tests (`level_chain.rs`, `engine/tests_level_chain.rs`)
- [x] Opt-in flag only if a stage is proven: none proven in the core (FX1 is LLE only), none added
- [x] Confirm the FX1 gain per program and trace the 0.811 factor (ns4-fx1g, D475)
- [ ] Hardware synth, organ and piano clips at a known fader (OQ86)

## Out of Scope
Default audio changes (D22 / D136 guard and owner approval).

## Summary of Changes
New `crates/nord-core/src/level_chain.rs` (10 tests), `engine/tests_level_chain.rs` (2 tests), research note, D369, OQ24 and ROADMAP lines. No render change. 2026-12-23: the D49 25 dB piano / organ spread is budgeted stage by stage (`docs/research/level-spread-budget.md`): 18.9 dB on the same clips, per clip.
