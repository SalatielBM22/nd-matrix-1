---
# ns4-h2vd
title: 'Perf: block render with the FX racks as independent jobs (#691)'
status: completed
type: task
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
parent: ns4-xc5n
---

## Context
Issue #691. Heavy presets miss the block deadline; spreading the racks over cores needs a block interface.

## Higher Goal
A typical program comfortably inside the deadline, with unchanged output.

## Acceptance Criteria
- [x] `ns4 bench` hashes of all scenarios and `render_hash` equal `main`
- [x] Test: every block length renders the frame by frame output bit for bit; jobs run in any order
- [x] Mean, p99 and instruction counts measured
- [x] Spec section and decision D1097

## Out of Scope
- SIMD, threads, the standalone and plugin callbacks

## Summary of Changes
`engine/block.rs` (`FxJob`, `BLOCK_MAX`). Numbers in `docs/research/block-render-691.md`.
