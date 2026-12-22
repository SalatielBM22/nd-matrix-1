---
# ns4-lg45
title: 'Layer level and velocity slopes: LLE against native, and the lane tap'
status: completed
type: task
priority: high
created_at: 2026-12-21T21:00:00Z
updated_at: 2026-12-21T23:00:00Z
parent: ns4-tg1t
---

**Context**: the `smp` census ([lle-smp-census](../docs/research/lle-smp-census.md)) reads large native minus LLE gaps at unity-gain lane taps.

**Higher Goal**: the native core matches the firmware, with the LLE as oracle.

**Acceptance Criteria**
- [x] Decompose the piano and sample median gaps into tap stages and the rest.
- [x] Level and velocity slopes, LLE against native, over the 121 programs.
- [x] Spread: outliers probed by changing one field.
- [x] Opt-in only where a native law disagrees (Dyn Comp, D450); `render_hash` unchanged.

**Out of Scope**: absolute level (OQ20), harness slot layout, sample velocity.

**Summary of Changes**: `tools/lle_level_patch.py`, `tools/lle_layer_slopes*.py`, `tools/lle_layer_intervene.py`, `--firmware-piano-dyn-comp`, [lle-layer-gain-slopes](../docs/research/lle-layer-gain-slopes.md), D450.
