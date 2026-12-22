---
# ns4-pr7h
title: 'Plugin: keep host edits across a preset load and a host reset'
status: completed
type: bug
priority: normal
created_at: 2026-12-22T06:30:00Z
updated_at: 2026-12-22T07:30:00Z
---

## Context
Found in the review of PR 1093. A Preset Library load holds shared parameter groups (layer switches, morph, layer effects) as a whole, so host values set before the load are no longer applied to a rebuilt engine. Reproduced by the review: turn Piano B on from the host, load an Organ preset, reset the host or move the playhead: Piano B turns off while the host still shows it on. Layer levels, scene, Touch and Mod overrides are already kept.

## Higher Goal
What the plugin plays after a host reset matches what it played before.

## Acceptance Criteria
- [x] Host edits outside what a preset writes (layer switches, morph, layer effects) survive an engine rebuild
- [x] A test reproduces the Piano B case above and fails without the fix
- [x] No allocation on the audio thread
- [x] The "Not done" row of `docs/specs/daw-plugin.md` is updated

## Out of Scope
Saving preset loads in the DAW project state.

## Summary of Changes
Each kept preset records the groups the host drove when it was loaded (`ProgramHold::running`). A rebuild writes those groups from the host (`Stage4Params::write_to_engine`) before replaying the preset; a replaced load hands its groups to the next one. Test: `host_edits_from_before_a_preset_survive_a_rebuild`.
