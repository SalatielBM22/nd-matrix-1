---
# ns4-dcck
title: Piano Dyn Comp crackles
status: completed
type: bug
priority: normal
created_at: 2026-12-22T21:00:00Z
updated_at: 2026-12-22T21:00:00Z
---

**Context**: Issue #1204. The compressor gain stepped from 1.0 to 1 + 0.35 a at its threshold, switching the level at audio rate.

**Higher Goal**: Dyn Comp changes dynamics only.

**Acceptance Criteria**

- [x] The gain is continuous (test `dyn_comp_gain_has_no_steps`).
- [ ] Confirmed by ear in a DAW.

**Out of Scope**: Running it in a DAW.

## Summary of Changes

The make-up gain applies on both sides of the threshold (`piano.rs`); spec piano-engine.md s5. Default sound (Dyn Comp off) unchanged.
