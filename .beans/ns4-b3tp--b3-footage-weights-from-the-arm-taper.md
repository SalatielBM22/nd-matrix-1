---
# ns4-b3tp
title: B3 footage weights from the ARM key taper table
status: completed
type: task
priority: normal
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context
`b3_keys::footage_column` (ASSUMED) reused the 4' column for 2 2/3' to 1'.

## Higher Goal
Settle ASSUMED organ values the firmware can answer.

## Acceptance Criteria
- [x] Table located, all nine footages, checked against captured and LLE weights.
- [x] Opt-in `--b3-key-weights`, read from the user's OS file; default render bit-identical to main.

## Out of Scope
Percussion, B3 Bass, making it the default.

## Summary of Changes
`organ/b3_key_taper.rs`; note `docs/research/organ-key-taper.md`.
