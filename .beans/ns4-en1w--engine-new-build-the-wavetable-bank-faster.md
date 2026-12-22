---
# ns4-en1w
title: 'Engine new: build the wavetable bank faster (#691, D476)'
status: completed
type: task
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context
The first `Stage4Engine::new` of a process took 88 ms in release; about 77% of its instructions built the wavetable bank.

## Higher Goal
Faster plugin activation (#691, #654).

## Acceptance Criteria
- [x] Bank bit-identical to the per-sample formula (unit test)
- [x] Bench and render hashes unchanged
- [x] Before and after measured

## Out of Scope
Tables shared between instances (separate beans), audio path.

## Summary of Changes
See D476. First construction 87.5 ms to 20 ms.
