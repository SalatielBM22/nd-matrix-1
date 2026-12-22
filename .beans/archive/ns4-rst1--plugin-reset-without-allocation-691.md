---
# ns4-rst1
title: 'Plugin reset() without allocation on the audio thread (#691)'
status: completed
type: bug
created_at: 2026-12-21T00:00:00Z
updated_at: 2026-12-21T00:00:00Z
parent: ns4-xc5n
---

## Context
`reset()` built a new engine: 18 to 29 ms and 194 allocations, on a thread that may be the audio thread.

## Higher Goal
No dropout when the host resets the plugin.

## Acceptance Criteria
- [x] No allocator call in `reset()` after `initialize`, with and without a program and sounds loaded
- [x] Output after a reset is bit-identical to a full rebuild
- [x] Decision and spec updated

## Out of Scope
- Host testing in a DAW

## Summary of Changes
- `spare_engine.rs`: one spare engine and a builder thread (D442); median reset 0.08 ms.
