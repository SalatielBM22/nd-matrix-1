---
# ns4-f7uq
title: Fix the load-sensitive ARM0 real-time underrun test
status: completed
type: bug
priority: normal
created_at: 2026-12-23T02:40:00Z
updated_at: 2026-12-23T02:40:00Z
---

## Context
`a_producer_slower_than_the_deadlines_counts_underruns_and_lateness` (`nord-arm`, `machine/consumer.rs`) asserted `underruns >= 8` of 10 ticks against a producer thread sleeping 3 ms per tick. A consumer woken late finds ticks already queued, which are not underruns: 24 of 100 runs failed (6 or 7 underruns) under 12 busy loops on 4 cores.

## Higher Goal
A test suite whose failures mean a defect, not a busy host.

## Acceptance Criteria
- [x] What is late does not depend on scheduling: `consume_deadlines` calls a hook when a deadline finds the queue empty, and the test sends that tick from the hook.
- [x] 500 of 500 runs passed under the same load.
- [x] The test fails when underruns are not counted, lateness is not recorded, or deadlines are not waited for.

## Out of Scope
The behaviour of `consume_realtime`.

## Summary of Changes
Replaced the test with `a_tick_missing_at_its_deadline_counts_an_underrun_and_its_lateness` (exact counts: 5 of 10 ticks late). Added `tick_delay_holds_every_tick_back` so `Config::tick_delay` stays tested.
