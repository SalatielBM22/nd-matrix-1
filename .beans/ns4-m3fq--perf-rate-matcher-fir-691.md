---
# ns4-m3fq
title: 'Perf: rate matcher FIR over contiguous slices (#691)'
status: completed
type: task
created_at: 2026-12-21T00:00:00Z
updated_at: 2026-12-21T00:00:00Z
parent: ns4-xc5n
---

## Context
Issue #691: audio CPU load. The rate matcher runs on every frame of the reverb and amp stages.

## Higher Goal
Cheaper blocks with bit-identical output.

## Acceptance Criteria
- [x] Hashes of `ns4 bench --scenario worst|typical|idle|organ-bass|organ-farfisa` equal a build of `main`
- [x] Test compares the new FIR with the indexed loop bit for bit

## Out of Scope
- SIMD dispatch, changing the summation order

## Summary of Changes
`fx/rate_fir.rs`. Numbers in `docs/research/fx-rate-match-speed-691.md`.
