---
# ns4-qm7d
title: 'Plugin: independent oscillator mode for Synth A, B and C'
status: completed
type: feature
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context
Follow-up to ns4-qm7c (PR #1071): the plugin had one `synth_osc_mode` for all three layers.

## Higher Goal
Each Synth layer keeps its own oscillator mode in a DAW project.

## Acceptance Criteria
- [x] B and C have their own parameter, default Follow; existing ids and ranges unchanged
- [x] Saved projects and `synth_osc_mode` automation behave as before
- [x] A pick on B / C changes only that layer; the OSC selector edits only the focused B / C
- [x] A pick raises a level only from 0; program loads change nothing
- [x] A pick on B / C keeps the program's hold on other Synth settings; no allocation on the audio thread
- [x] `daw-plugin.md`, `synth-engine.md`, D1092
- [ ] Checked in a DAW

## Out of Scope
Per-layer versions of the other shared Synth parameters; saving picked sample audio in the project.

## Summary of Changes
`synth_{b,c}_osc_mode`, hold groups `SynthModeB` / `SynthModeC`, editor mapping and readback, level-from-zero rule in `library/poll.rs`.
