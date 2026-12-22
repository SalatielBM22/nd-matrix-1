---
# ns4-fxw1
title: 'Perf: FX racks on worker threads (#691, #654)'
status: completed
type: task
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
parent: ns4-xc5n
---

## Context
Issues #691 and #654. Heavy presets miss the block deadline; D1097 made the seven layer racks independent jobs.

## Higher Goal
Heavy presets inside the deadline on multi core hosts, with unchanged output.

## Acceptance Criteria
- [x] `ns4 bench` hashes of all scenarios and `render_hash` equal `main`
- [x] No allocation, lock or blocking call added on the audio path
- [x] Standalone and plugin callbacks use the block render; single core fallback
- [x] Mean, p99 and worst block measured over 5 runs, back to back and paced
- [x] Spec and decision D1103

## Out of Scope
- Parallel layer generation, the shared reverb, default on
- Windows, macOS and DAW measurements (ROADMAP item stays open)

## Summary of Changes
`fx_pool/`, `engine/block.rs` (`render_frames`, FX stage on the pool), standalone and plugin callbacks, `ns4 bench --fx-workers`. Numbers in `docs/research/fx-worker-pool.md`.
