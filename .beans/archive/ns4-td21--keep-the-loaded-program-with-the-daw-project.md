---
# ns4-td21
title: 'Plugin: keep the loaded program with the DAW project (TD-21)'
status: completed
type: task
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context
TD-21: a loaded program was not saved with the project, and touching one control collapsed its parameter group to host values. Builds on the preset load path of PR #1093.

## Higher Goal
A reopened DAW project sounds as it did when saved.

## Acceptance Criteria
- [x] Program, presets and hand-picked banks are restored on reopen
- [x] A touched control changes only its own value
- [x] No allocation or lock on the audio thread; parameter ids unchanged
- [x] Projects saved before load as before
- [x] `daw-plugin.md`, `TECH_DEBT.md`, decision record
- [ ] Checked in a DAW

## Out of Scope
Pushing loaded values into host parameters (still TD-21).

## Summary of Changes
`program_hold/{gate,restore}.rs` (per-parameter hold), `saved_sound.rs` in the `library-state` persist key, restore in `initialize`, `RESTORE_BANKS` in the library worker.
