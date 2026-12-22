---
# ns4-b3gn
title: 'B3 processor stage: measure its cost and run the native generator'
status: completed
type: task
priority: normal
created_at: 2026-12-22T20:10:00Z
updated_at: 2026-12-22T20:10:00Z
---

## Context
ROADMAP 7b.3, real time firmware organ stages (TD-15). The B3 processor stage had no benchmark, and it ran the generator it shares with the Bass stage on the interpreter.

## Higher Goal
The firmware organ stages run in real time.

## Acceptance Criteria
- [x] `organ_fw_bench` and `ns4 bench --scenario organ-b3` measure the stage
- [x] The B3 stage runs the native generator, bit identical on the whole DM window
- [x] Before and after on one host, output hashes equal

## Out of Scope
Native equations of the B3 processor `0x121E2B`. The fast f64 oscillator for B3 (not bit identical).

## Summary of Changes
`fits` split into `fits_gen` / `fits_main`; `new_b3` enables the native generator; bench scenario and tool row; docs.
