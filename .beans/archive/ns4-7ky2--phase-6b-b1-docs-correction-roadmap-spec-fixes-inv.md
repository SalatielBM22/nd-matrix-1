---
# ns4-7ky2
title: 'Phase 6b B1: docs correction (ROADMAP, spec fixes, inventory spec, D15)'
status: completed
type: task
priority: normal
created_at: 2026-11-12T21:36:06Z
updated_at: 2026-12-22T19:06:36Z
parent: ns4-xc5n
---

## Context
Phase 6 panel ticks overstate completion and the visual spec has known discrepancies with the manual.

Plan: `docs/ROADMAP.md` Phase 6b, `docs/specs/control-inventory.md`, decision D15 in `docs/DECISIONS.md`, OQ8..OQ14 in `docs/OPEN-QUESTIONS.md`.

## Higher Goal
Every Nord Stage 4 front-panel control from the manual exists in the emulator with a layout rect, a renderer and a binding (Bound, UiOnly or Unsupported), drawn as a 2.5D panel shared by the standalone app and the plugin editor.

## Acceptance Criteria
- [x] Reopen Phase 6 bay checkboxes and add Phase 6b to docs/ROADMAP.md
- [x] Add docs/specs/control-inventory.md and index it in docs/specs/README.md
- [x] Add Known discrepancies to docs/specs/visual-style-and-panel.md
- [x] Record D15 (proposed) and OQ8..OQ14
- [x] Planning PR merged

## Out of Scope
- Redistributing Clavia photos, manuals or firmware; `.reference/` stays git-ignored
- Renaming or removing host parameter IDs shipped by the DAW plugin (stable contract)

## Summary of Changes

Reconciled 2026-12-22 against origin/main: The Phase 6b planning PR #57 is merged. docs/ROADMAP.md reopens the Phase 6 panel boxes and has a Phase 6b section, docs/specs/control-inventory.md is indexed in docs/specs/README.md, and docs/specs/visual-style-and-panel.md section 4.6 lists the known discrepancies. D15 is recorded as docs/decisions/D015-hybrid-blender-baked-sprite-egui-painter-25d-rendering.md.
