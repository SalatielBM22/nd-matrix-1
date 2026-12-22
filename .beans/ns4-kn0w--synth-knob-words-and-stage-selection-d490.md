---
# ns4-kn0w
title: Synth knob to strip word maps and stage selection (D490)
status: completed
type: task
priority: normal
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context

All ANALOG synth stage models exist, but the knob to strip word maps and the stage selection were ASSUMED.

## Higher Goal

A native Rust core that matches the firmware.

## Acceptance Criteria

- [x] Table per knob and per type with law, evidence and max error
- [x] Tests that fail without the change
- [x] Opt-in implementation, default render_hash unchanged
- [x] Program sweep numbers for a default flip

## Out of Scope

Default flip; `synth_validate.py` score (lesson video not available); shape word link; unmodelled analog waves.

## Summary of Changes

`--synth-knob-words`, `synth/fw_knob_words.rs`, `synth_knob_dump`, `tools/synth_knob_words.py`, D490, `docs/research/synth-knob-words.md`.
