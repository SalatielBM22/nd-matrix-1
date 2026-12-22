---
# ns4-qm7c
title: 'Synth B/C sample pick leaves the layer in its old oscillator mode'
status: completed
type: bug
created_at: 2026-12-21T00:00:00Z
updated_at: 2026-12-21T00:00:00Z
---

## Context
Follow-up to #969 / #1047. A user pick of a Synth sample switched only layer A to Sample mode (`library/poll.rs`).

## Higher Goal
A picked sample plays on the Synth layer it went into.

## Acceptance Criteria
- [x] B and C switch to Sample mode in the engine, physical panel and Modern UI view on a user pick
- [x] Program loads unchanged
- [x] Plugin path checked (shared `synth_osc_mode` parameter)
- [x] Tests and `docs/specs` updated

## Out of Scope
Level of Synth B / C after a pick (plugin parameter default 0); a per-layer plugin oscillator mode parameter.

## Summary of Changes
In the standalone, `poll.rs` sends a per-layer OscMode edit for B / C and flags the Modern UI view (`synth_sample_picks`). The plugin keeps its shared mode. Tests in `library/poll_sample_mode_tests.rs`. Spec rows in `synth-engine.md` and `daw-plugin.md`.
