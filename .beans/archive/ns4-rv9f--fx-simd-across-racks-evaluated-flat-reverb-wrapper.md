---
# ns4-rv9f
title: 'FX: SIMD across racks evaluated; flat reverb wrapper'
status: completed
type: task
created_at: 2026-12-22T18:30:00Z
updated_at: 2026-12-22T18:30:00Z
---

## Context
Heavy presets miss the block deadline (#691). The block render (D1097) makes the racks independent jobs.

## Higher Goal
Render heavy presets faster with bit identical output.

## Acceptance Criteria
- [x] Profile and measured prototype of one SIMD lane per rack
- [x] Stop rule applied (under 10 % of a worst case block: not built)
- [x] Flat reverb wrapper, differential test against the generated port, equal hashes

## Out of Scope
Flat reverb core, aarch64 and Windows measurements.

## Summary of Changes
fx/fw_rvbm_flat.rs, Fp::add2/sub2/mul2, docs/research/fx-chain-simd-691.md.
