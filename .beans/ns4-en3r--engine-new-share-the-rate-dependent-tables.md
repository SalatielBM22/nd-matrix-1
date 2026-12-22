---
# ns4-en3r
title: 'Engine new: share the sample-rate dependent tables (#691, D478)'
status: completed
type: task
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context
Each FX chain built its own converter tables and each piano layer its own placeholder instrument.

## Higher Goal
Faster and lighter engine construction (#691, #654).

## Acceptance Criteria
- [x] One table per rate, shared (unit tests)
- [x] Bench, render and multi-rate hashes unchanged
- [x] No lock, allocation or initialisation added to the audio path

## Out of Scope
Delay line sizes, organ tables, wavetable bank.

## Summary of Changes
See D478.
