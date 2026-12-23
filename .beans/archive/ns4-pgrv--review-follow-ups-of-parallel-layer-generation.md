---
# ns4-pgrv
title: Review follow-ups of parallel layer generation
status: completed
type: task
created_at: 2026-12-22T19:10:00Z
updated_at: 2026-12-22T19:30:00Z
parent: ns4-xc5n
---

## Context
Review of PR #1201 left four small notes.

## Higher Goal
Keep the parallel render safe and its tests on the code that runs.

## Acceptance Criteria
- [x] A panic in either stage leaves the engine its pool
- [x] The swell test covers the function the organ job runs
- [x] `BLOCK_MAX` fits the reset mask, checked at compile time
- [x] No comment says the pool runs only FX racks

## Out of Scope
The slowest block with workers, fusing the two stages.

## Summary of Changes
The four notes above, output unchanged.
