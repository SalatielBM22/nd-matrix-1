---
# ns4-t35d
title: Delete uncompiled classic-panel directories (TD-35)
status: completed
type: task
priority: normal
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context
`panel/bay_effects/`, `bay_master/` and `bay_synth/` stayed behind when 6556cf61 removed the classic panel. Nothing declared them.

## Higher Goal
Code in the tree is code that compiles and runs.

## Acceptance Criteria
- [x] Three directories deleted
- [x] `StateEcho` and the `SynthUi` SOLO flag removed
- [x] Docs updated, TD-35 closed, remaining unreachable code recorded as TD-37

## Out of Scope
The rest of the unreachable classic-panel model (TD-37). Behaviour and default audio.

## Summary of Changes
Deleted the three directories and the two `ui_state` items; updated the docs that pointed at them.
