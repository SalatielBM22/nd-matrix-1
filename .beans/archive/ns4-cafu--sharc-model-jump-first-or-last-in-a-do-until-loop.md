---
# ns4-cafu
title: 'SHARC model: jump first or last in a DO UNTIL loop body'
status: completed
type: task
priority: normal
created_at: 2026-11-29T03:28:39Z
updated_at: 2026-12-22T18:00:00Z
---

## Context
PR #747 pinned 126 of 440 simulator cases where the model differs: a jump to the next instruction as the first body instruction, or one of the last two (assembler warning ea2019). The simulator skips the instruction after the loop and, for a jump first with the condition true at entry, the body instruction the jump lands on.

## Higher Goal
`nord-sharc` executes loops exactly like the CCES simulator, so firmware loops with jumps inside run bit-identically.

## Acceptance Criteria
- [x] A trace probe on the CCES simulator shows which body instructions execute for each jump position.
- [x] `arith_loop.rs` reproduces the simulator in all 440 branch cases; the pinned-difference test becomes an exact test.
- [x] Firmware images (FX, PNO, ORG, SY1SY2, SMP start-up gates) run unchanged or any change is explained.

## Out of Scope
Counter (`LCE`) loops with jumps, calls in the body, conditional jumps (listed as follow-ups in sharc-loops.md).

## Finding (2026-11-29)
Firmware has no plausible non-LCE `DO UNTIL` loops except the SY1SY2 boot kernel, so the difference is dormant. Trace data is committed (`trace_*`); a fix needs a fetch-level loop model. Deferred, not scheduled.

## Summary of Changes
`core/arith_jump.rs`: a jump to the next instruction as the first or second to last body instruction of an arithmetic loop ends the loop early when the condition holds. All 440 `branch` cases and 60 `trace` cases match; the pinned-difference test is now exact. A fitted rule was enough, no fetch-level loop model (`docs/research/sharc-loops.md`).

Firmware images: run by the owner on their machine (the cloud environment has none), 8 of 8 outputs identical before and after the change, start-up and idle only (PR 1176).
