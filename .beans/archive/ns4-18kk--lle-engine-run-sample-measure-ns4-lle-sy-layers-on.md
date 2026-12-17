---
# ns4-18kk
title: 'lle_engine_run --sample: measure NS4_LLE_SY_LAYERS on layer B/C SAMPLE programs'
status: completed
type: task
created_at: 2026-12-17T03:31:50Z
updated_at: 2026-12-17T03:31:50Z
---

**Context**
PR 886 (D310) routes SY words 2..5 to FX1 layer buses (opt-in); not measured because lle_engine_run could not bind a layer B/C sample.

**Higher Goal**
LLE as the only oracle for the native core.

**Acceptance Criteria**
- [x] lle_engine_run --sample binds layer B and C samples
- [x] Render flag off and on, compare against native (docs/research/lle-sy-layers-measured.md)
- [x] Report whether the native core needs an adjustment (not decided, confounded)

**Out of Scope**
Default flips, own-sample flash mount, piano layers.

## Summary of Changes
--sample option, sample.rs, research note.
