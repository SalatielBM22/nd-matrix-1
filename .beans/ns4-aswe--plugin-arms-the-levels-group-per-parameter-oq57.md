---
# ns4-aswe
title: Plugin arms the Levels group per parameter (OQ57)
status: completed
type: task
created_at: 2026-12-18T20:09:48Z
updated_at: 2026-12-18T20:09:48Z
---

## Context

A:11 (and any program) plays its stored layer levels until a level or the master level moves; then `sync_levels` rewrote all seven from the host defaults (organ 0.299 to 0.64, piano A 0.992 to 0.68, piano B 0.425 to 0).

## Higher Goal

The plugin plays a program like the hardware: edits change only what was edited.

## Acceptance Criteria

- [x] Failing test first, then fix: moving one level or the master level leaves the other stored levels
- [x] Load resets, restore and panel display handled
- [x] D328, daw-plugin spec, OQ57 closed, bean ns4-a11l ticked

## Out of Scope

Writing the program levels into the host parameters; DAW confirmation.

## Summary of Changes

`program_hold/levels.rs`, `core_sync.rs::sync_levels`, `editor/index.rs`, tests `level_rearm_tests.rs`.
