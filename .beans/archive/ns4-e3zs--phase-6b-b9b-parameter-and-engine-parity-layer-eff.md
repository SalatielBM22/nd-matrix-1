---
# ns4-e3zs
title: 'Phase 6b B9b: parameter and engine parity - layer effects'
status: completed
type: task
created_at: 2026-11-12T21:36:10Z
updated_at: 2026-12-23T00:00:00Z
parent: ns4-xc5n
blocked_by:
    - ns4-xhbf
---

## Context
Hardware controls for layer effects lack engine state or host parameters.

Plan: `docs/ROADMAP.md` Phase 6b, `docs/specs/control-inventory.md`, decision D15 in `docs/DECISIONS.md`, OQ8..OQ14 in `docs/OPEN-QUESTIONS.md`.

## Higher Goal
Every Nord Stage 4 front-panel control from the manual exists in the emulator with a layout rect, a renderer and a binding (Bound, UiOnly or Unsupported), drawn as a 2.5D panel shared by the standalone app and the plugin editor.

## Acceptance Criteria
- [x] Missing engine state and host params added (additive IDs only, nested params_*.rs files)
- [x] Real-time rules hold (no allocation/locks in process_block)
- [x] Unit tests per new parameter; specs updated (`crates/nord-plugin/src/fx_extra_params.rs`, `fx_sharing_params.rs`, `fx_variation_params.rs`, `fx_selectors.rs`; [effects-and-routing](../../docs/specs/effects-and-routing.md) s2.8)

## Out of Scope
- Redistributing Clavia photos, manuals or firmware; `.reference/` stays git-ignored
- Renaming or removing host parameter IDs shipped by the DAW plugin (stable contract)

## Summary of Changes
- Second slice (feat/fx-global-rotary-variations): Mod 1/2 VARIATION, Wah PED, TO ROTARY routing, GLOBAL Delay/Comp/Reverb, GROUP Piano/Synth, Master Clock division host param (`fxy_*`). Still open: A-WAH, PUMP, SPIN engine types.
- 2026-12-23: closed. The A-WAH, PUMP and SPIN types listed as open exist (`fx/types.rs`, `plugin/fx_selectors.rs`; tests in `fx/mod1_dynamic.rs`, `fx/mod2_spin.rs`). The inventory has 0 `Unsupported` ([control-inventory](../../docs/specs/control-inventory.md) s10) and no `FxEdit` command is in the no-host-parameter list (`crates/nord-plugin/src/editor/modern_coverage_tests.rs`).
