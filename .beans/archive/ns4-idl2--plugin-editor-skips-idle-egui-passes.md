---
# ns4-idl2
title: Plugin editor skips idle egui passes (issue 691)
status: completed
type: task
created_at: 2026-12-22T01:00:00Z
updated_at: 2026-12-22T01:00:00Z
---

## Context
After D443 the egui layout pass still ran every 15 ms tick on the host UI thread.

## Higher Goal
An idle editor costs next to no CPU, with no added input latency and no stale meters (issue #691).

## Acceptance Criteria
- [x] Pass measured (1.0 ms mean) and skipped while input and drawn state are unchanged
- [x] Tests for the gate, the probe and the window glue
- [x] Click, keybed key and unmap / map checked by screenshot under Xvfb
- [x] The non-GL threads of the plugin standalone identified

## Out of Scope
Engine DSP on the dummy audio thread, baseview's frame loop, Windows, macOS, GPU, DAW.

## Summary of Changes
`egui-baseview` pass gate and change probe, `nord-plugin` `editor/idle_probe.rs`, D463. Editor window thread 16.2 % to 10.1 % of one core idle under Xvfb.
