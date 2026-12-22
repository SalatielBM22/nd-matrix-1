---
# ns4-pgen
title: Generate the engine layers as independent jobs
status: completed
type: task
created_at: 2026-12-22T17:00:00Z
updated_at: 2026-12-22T17:00:00Z
parent: ns4-xc5n
---

## Context
The FX racks already run on the FxPool (D1164); layer generation is now the largest serial part of a heavy block.

## Higher Goal
Render heavy presets faster with bit identical output.

## Acceptance Criteria
- [x] Generation split per layer (organ A and B in one job), bit identical on one thread
- [x] Jobs run on the FxPool; mean, p99 and late blocks measured with and without workers
- [x] Stop rule checked: the gain is over 10 % of a worst case block

## Out of Scope
SIMD across FX racks, the mix stage, fusing generation with the FX stage.

## Summary of Changes
`engine/generate/` renders each layer as its own job on the FX pool, in a fork/join before the FX one, bit identical. PR #1201, D1201, [measurements](../../docs/research/fx-worker-pool.md) section 6.
