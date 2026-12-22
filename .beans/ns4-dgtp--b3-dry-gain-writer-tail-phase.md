---
# ns4-dgtp
title: 'Close the B3 dry gain writer and tail phase rows'
status: completed
type: task
priority: normal
created_at: 2026-12-22T17:45:00Z
updated_at: 2026-12-22T17:45:00Z
---

## Context
Docs and code still called `DRY_GAIN` assumed with no ARM writer, and listed the tail phase as open.

## Higher Goal
Open rows are open only when something is unknown.

## Acceptance Criteria
- [x] Dry gain writer named, tag VERIFIED with a reproducible check
- [x] Tail phase: what it can and cannot change is written down
- [x] ROADMAP, spec, OQ16 and research agree

## Out of Scope
Multi-write `A`, drawbar sweep, wheel start phases, the hardware clip.

## Summary of Changes
Doc comments in `b3_weights.rs` and `b3_tail.rs`; spec 3.1.6 table, `organ-b3-tail.md`, OQ16, ROADMAP. No behaviour change.
