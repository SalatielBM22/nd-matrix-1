---
# ns4-t6qn
title: 'Perf: firmware multi-tap reverb registers in locals (#691)'
status: completed
type: task
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
parent: ns4-xc5n
---

## Context
Issue #691. Factory programs run seven firmware reverbs; it is their largest cost.

## Higher Goal
Cheaper blocks with bit-identical output.

## Acceptance Criteria
- [x] Hashes of the five `ns4 bench` scenarios and of `fx_reverb_speed` equal `main`
- [x] Generator and test updated; `--check` clean

## Out of Scope
- Spring reverb, SIMD, sharing work between racks

## Summary of Changes
The generated steps keep the data registers in a local. Numbers in `docs/research/fw-reverb-register-locals-691.md`.
