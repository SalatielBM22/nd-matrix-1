---
# ns4-ptr9
title: 'Decode Program Transpose from .ns4p (OQ64)'
status: completed
type: task
created_at: 2026-12-22T05:30:00Z
updated_at: 2026-12-22T05:30:00Z
---

## Context
OQ64: `GlobalProgramDecoded::unpack` hard-coded `transpose: 0`; the bit position was unknown.

## Higher Goal
Loaded programs sound as on the instrument, with the firmware as oracle.

## Acceptance Criteria
- [x] Bit position and encoding proven from the ARM
- [x] Decode and lossless pack
- [x] Apply on load as an opt-in, default unchanged with a test

## Out of Scope
Default flip (owner decides).

## Summary of Changes
`cbin/program_transpose.rs`, `--firmware-program-transpose`, `tools/arm_program_transpose.py`, docs/research/program-transpose.md.
