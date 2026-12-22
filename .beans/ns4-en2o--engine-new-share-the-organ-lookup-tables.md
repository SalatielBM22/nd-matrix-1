---
# ns4-en2o
title: 'Engine new: share the organ lookup tables (#691, D477)'
status: completed
type: task
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context
Every engine rebuilt the B3 wheel, tonewheel x and Vox step tables three times.

## Higher Goal
Faster and lighter engine construction (#691, #654).

## Acceptance Criteria
- [x] Tables built once per process, shared by `Arc` (unit tests)
- [x] Bench and render hashes unchanged
- [x] No lock, allocation or initialisation on the audio path

## Out of Scope
Sample-rate dependent tables.

## Summary of Changes
See D477. Warm construction 15 ms to 11 ms.
