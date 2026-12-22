---
# ns4-pw8k
title: B3 percussion key weights from the ARM table
status: completed
type: task
priority: normal
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context
The percussion partial took the 4' column of the captured drawbar rows. The ARM sends a separate percussion word per key, which the B3 processor reads (D465).

## Higher Goal
Settle ASSUMED organ values the firmware can answer.

## Acceptance Criteria
- [x] Weight choice confirmed from the evidence (D465).
- [x] Table located, checked bit exact against the captured weights on v1.66 and v1.68.
- [x] Opt-in `--b3-percussion-weights`, read from the user's OS file; default render identical.

## Out of Scope
Making it the default, the absolute percussion level, B3 Bass, the `--b3-processor` stage.

## Summary of Changes
`organ/b3_perc_weights.rs`; note `docs/research/organ-percussion-key-weights.md`.
