---
# ns4-pr7h
title: 'Plugin: keep host edits across a preset load and a host reset'
status: todo
type: bug
priority: normal
created_at: 2026-12-22T06:30:00Z
updated_at: 2026-12-22T06:30:00Z
---

## Context
Found in the review of PR 1093. A Preset Library load holds shared parameter groups (layer switches, morph, layer effects) as a whole, so host values set before the load are no longer applied to a rebuilt engine. Reproduced by the review: turn Piano B on from the host, load an Organ preset, reset the host or move the playhead: Piano B turns off while the host still shows it on. Layer levels, scene, Touch and Mod overrides are already kept.

## Higher Goal
What the plugin plays after a host reset matches what it played before.

## Acceptance Criteria
- [ ] Host edits outside what a preset writes (layer switches, morph, layer effects) survive an engine rebuild
- [ ] A test reproduces the Piano B case above and fails without the fix
- [ ] No allocation on the audio thread
- [ ] The "Not done" row of `docs/specs/daw-plugin.md` is updated

## Out of Scope
Saving preset loads in the DAW project state.
