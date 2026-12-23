---
# ns4-pdnr
title: 'Piano pedal noise and string resonance: what the firmware does'
status: in-progress
type: task
priority: normal
created_at: 2026-12-23T00:00:00Z
updated_at: 2026-12-23T00:00:00Z
---

## Context

`piano.rs` makes pedal noise from random noise and string resonance from 12 resonators. Both are invented.

## Higher Goal

Port what the firmware does, as default-off switches checked against it.

## Acceptance Criteria

- [x] Say whether pedal noise is recorded in the `.npno` files
- [x] Read how the firmware stores both menu levels
- [ ] Obtain the pedal noise companion files and find the pedal event caller
- [ ] Establish what plays string resonance
- [ ] Port each as a default-off switch

## Out of Scope

Changing the current defaults.

## Summary of Changes

Research note `docs/research/piano-pedal-noise-resonance.md` and OQ91. No code.
