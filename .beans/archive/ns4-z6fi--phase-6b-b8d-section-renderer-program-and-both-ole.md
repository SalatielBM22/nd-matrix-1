---
# ns4-z6fi
title: 'Phase 6b B8d: section renderer - program and both OLEDs'
status: scrapped
type: task
priority: normal
created_at: 2026-11-12T21:36:09Z
updated_at: 2026-12-22T19:11:08Z
parent: ns4-xc5n
blocked_by:
    - ns4-3n0d
    - ns4-q6p7
    - ns4-7cv6
    - ns4-77s9
---

## Context
Section renderer for program and both OLEDs in crates/nord-panel/src/render and layout.

Plan: `docs/ROADMAP.md` Phase 6b, `docs/specs/control-inventory.md`, decision D15 in `docs/DECISIONS.md`, OQ8..OQ14 in `docs/OPEN-QUESTIONS.md`.

## Higher Goal
Every Nord Stage 4 front-panel control from the manual exists in the emulator with a layout rect, a renderer and a binding (Bound, UiOnly or Unsupported), drawn as a 2.5D panel shared by the standalone app and the plugin editor.

## Acceptance Criteria
- [ ] Every inventory control in the section has a layout rect, renderer and binding
- [ ] Golden image for the section
- [ ] No overlaps; controls inside section bounds

## Out of Scope
- Redistributing Clavia photos, manuals or firmware; `.reference/` stays git-ignored
- Renaming or removing host parameter IDs shipped by the DAW plugin (stable contract)

## Summary of Changes
Standalone (`nord-gui`): all 56 Program ids drawn at layout rectangles; 8 menu pages, Solo and Pedal Tap dimmed with a tooltip (`panel/bay_program/coverage_tests.rs`). Open: golden image, menu contents, plugin editor.

## Reasons for Scrapping
Owner decision 2026-12-22 ([D1207](../../docs/decisions/D1207-scrap-the-classic-25d-panel-tasks.md)): the classic 2.5D panel was removed in commit 6556cf61, so this task no longer has a target. Unticked items are not delivered.
