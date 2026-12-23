---
# ns4-h7he
title: 'Phase 6b B9c: parameter and engine parity - organ and piano per layer'
status: todo
type: task
created_at: 2026-11-12T21:36:10Z
updated_at: 2026-12-23T00:00:00Z
parent: ns4-xc5n
blocked_by:
    - ns4-xhbf
---

## Context
Hardware controls for organ and piano per layer lack engine state or host parameters.

Plan: `docs/ROADMAP.md` Phase 6b, `docs/specs/control-inventory.md`, decision D15 in `docs/DECISIONS.md`, OQ8..OQ14 in `docs/OPEN-QUESTIONS.md`.

## Higher Goal
Every Nord Stage 4 front-panel control from the manual exists in the emulator with a layout rect, a renderer and a binding (Bound, UiOnly or Unsupported), drawn as a 2.5D panel shared by the standalone app and the plugin editor.

## Acceptance Criteria
- [ ] Missing engine state and host params added (additive IDs only, nested params_*.rs files)
- [x] Real-time rules hold (no allocation/locks in process_block)
- [x] Unit tests per new parameter; specs updated

## Out of Scope
- Redistributing Clavia photos, manuals or firmware; `.reference/` stays git-ignored
- Renaming or removing host parameter IDs shipped by the DAW plugin (stable contract)

## Summary of Changes
- GUI rewire (feat/gui-rewire-organ-piano): Organ/Piano section ON, Organ POLY percussion, Preset/Drawbar Live + SYNC, per-layer KB ZONE (`engine/zone_assign.rs`), Aux KB LEDs, Rotary ORGAN/ANGLE now sent to the engine and bound in the inventory. Still open: `piano.select_dial`, the Synth strip ON / KB ZONE / Aux LEDs.

2026-12-23: the Synth strip items listed as open are bound ([control-inventory](../docs/specs/control-inventory.md) s9b) and `piano.select_dial` is now `UiOnly` (s10: 0 `Unsupported`). Remaining for the first criterion: no host parameter for Organ and Piano KB ZONE and Aux KB (`crates/nord-plugin/src/editor/modern_coverage_tests.rs` `UI_ONLY`) or for the piano model dial.
