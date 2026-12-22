---
# ns4-fxpr
title: 'LLE: run the FX cores once per 2 frames'
status: todo
type: task
priority: high
created_at: 2026-12-22T21:00:00Z
updated_at: 2026-12-22T21:00:00Z
parent: ns4-lle1
---

## Context
`lle_engine_run` calls each FX unit once per 4 frames; the firmware calls it once per 2 ([fx-same-input](../docs/research/fx-same-input.md) s6, [fx-unit-rates](../docs/research/fx-unit-rates.md) s2). A piano unit skips half the signal and a synth unit runs at `F`, not `2F`. EMPIRICAL.

## Higher Goal
The oracle is right about the FX, so the native core can be measured against it.

## Acceptance Criteria
- [ ] `tools/lle_fx_call_rate.py` reports one call per 2.00 frames
- [ ] The input stage passes every frame to the FX cores
- [ ] The full-sound and same-input censuses are rerun

## Out of Scope
Native effects and their defaults.
