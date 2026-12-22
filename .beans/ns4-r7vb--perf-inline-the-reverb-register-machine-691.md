---
# ns4-r7vb
title: 'Perf: cheaper firmware reverb register machine (#691)'
status: completed
type: task
created_at: 2026-12-21T00:00:00Z
updated_at: 2026-12-21T00:00:00Z
parent: ns4-xc5n
---

## Context
Issue #691: audio CPU load. With the firmware reverb on by default (D410) it is the largest cost of `ns4 bench` (about 64 % of the instructions of `typical`).

## Higher Goal
Cheaper blocks with bit-identical output.

## Acceptance Criteria
- [x] Hashes of `ns4 bench --scenario worst|typical|idle|organ-bass|organ-farfisa` equal a build of `main`
- [x] Fewer instructions per block, measured with callgrind
- [x] Unit test for the new lookup

## Out of Scope
- SIMD lanes, a different executor for the generated steps

## Summary of Changes
Inlined the register machine arithmetic and added `PageMap::whole_page`. Numbers in `docs/research/fw-reverb-speed.md`.
