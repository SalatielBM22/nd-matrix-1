---
# ns4-bteq
title: 'SY and SMP boot-state equality'
status: completed
type: task
priority: normal
created_at: 2026-12-22T17:30:00Z
updated_at: 2026-12-22T17:30:00Z
---

## Context
PNO, ORG and FX cores read back the ARM boot words; SY and SMP were not checked (no pass runner then).

## Higher Goal
The oracle holds the same state as the instrument on every chip.

## Acceptance Criteria
- [x] Every data word the ARM sends to SY and SMP is read back after a run
- [x] A differing word is explained by a write watch
- [x] Reproducible tool with unit tests

## Out of Scope
The L2 table; audio from SY / SMP.

## Summary of Changes
`tools/sharc_boot_equality.py` and test; `arm-boot-state.md`, ROADMAP (also the stale Farfisa state row).
