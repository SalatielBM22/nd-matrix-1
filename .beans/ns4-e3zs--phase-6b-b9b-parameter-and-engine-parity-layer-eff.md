---
# ns4-e3zs
title: 'Phase 6b B9b: parameter and engine parity - layer effects'
status: todo
type: task
created_at: 2026-11-12T21:36:10Z
updated_at: 2026-11-12T21:36:10Z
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
- [ ] Unit tests per new parameter; specs updated

## Out of Scope
- Redistributing Clavia photos, manuals or firmware; `.reference/` stays git-ignored
- Renaming or removing host parameter IDs shipped by the DAW plugin (stable contract)

## Summary of Changes
- Second slice (feat/fx-global-rotary-variations): Mod 1/2 VARIATION, Wah PED, TO ROTARY routing, GLOBAL Delay/Comp/Reverb, GROUP Piano/Synth, Master Clock division host param (`fxy_*`). Still open: A-WAH, PUMP, SPIN engine types.
