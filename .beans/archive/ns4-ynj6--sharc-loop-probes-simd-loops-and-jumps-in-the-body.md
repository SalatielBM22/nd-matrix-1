---
# ns4-ynj6
title: 'SHARC loop probes: SIMD loops and jumps in the body on the CCES simulator'
status: completed
type: task
priority: normal
created_at: 2026-11-29T03:20:47Z
updated_at: 2026-11-29T03:20:57Z
---

## Context
The arithmetic loop evaluation point was VERIFIED only for plain loops. SIMD loops and jumps inside the body were ASSUMED (sharc-leftovers.md). The CCES trial is ending, so the simulator probes run now.

## Higher Goal
Promote ASSUMED SHARC sequencer behaviour to VERIFIED while the CCES licence is available.

## Acceptance Criteria
- [x] `gen_loops_probe.py` has `branch` and `simd` variants; dumps and fixtures from the CCES 2.12.1 ADSP-21489 simulator are committed.
- [x] `loops_measured.rs` runs both against the model; known differences are pinned, not skipped.
- [x] sharc-loops.md and sharc-leftovers.md updated.

## Out of Scope
Changing the model for a jump first or last in a loop body; type-2c and SEC probes (next PRs).

## Summary of Changes
- `gen_loops_probe.py` `branch` (440 cases) and `simd` (300 cases) variants; fixtures, dumps, case lists in `docs/research/sharc-seq/`.
- `loops_measured.rs`: exact tests for SIMD loops and jumps at body index 1..n-3; 126 first/last-position cases pinned as a known difference.
- SIMD loop end condition now VERIFIED; docs updated.
