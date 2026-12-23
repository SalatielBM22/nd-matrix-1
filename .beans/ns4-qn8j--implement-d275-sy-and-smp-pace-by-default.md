---
# ns4-qn8j
title: 'Implement D275: SY and SMP pace by default'
status: in-progress
type: task
created_at: 2026-12-01T22:30:54Z
updated_at: 2026-12-23T00:00:00Z
parent: ns4-lle1
---

## Context
D275 (accepted 2026-12-01): SY and SMP chips pace the ARM message pairs by default.

## Higher Goal
SAMPLE programs voice by default in the LLE harness; no wrong SMP tap.

## Acceptance Criteria
- [x] SyModel::new and smp default to pace 1; --fifo-pace 0 and the unpaced chip token opt out
- [x] Tests, specs, D275 status updated
- [x] Golden sy-key and smp-key measured
- [ ] Group-aware pace so the boot-log nodes can pace (follow-up)

## Out of Scope
Golden silence cause, SY mechanism proof.

## 2026-12-23
D283 (2026-12-05) covers the live engine and the golden nodes another way: burst for the first 200 FIFO feeds, then pace 1. A group-aware pace is still not implemented; scrap the box if D283 is enough.
