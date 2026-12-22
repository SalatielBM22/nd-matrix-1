---
# ns4-syf5
title: 'SY pitch entry writer: unblock the flash service loop (opt-in, D1085)'
status: completed
type: task
priority: normal
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context
OQ22: no writer of the Sample pitch entry `e` (`DM(0x9354A..)`) is known. With the served library the SY interrupt waited on `DM(0x93DF6)` ([lle-flash-reads](../docs/research/lle-flash-reads.md) follow-up 1).

## Higher Goal
Firmware-true Sample pitch in the LLE engine.

## Acceptance Criteria
- [x] The SY interrupt can receive the bus release, opt-in only
- [x] Store watch of the entry window and step word with a played note
- [x] Default digest unchanged
- [x] No firmware bytes or tables committed

## Out of Scope
Changing any default; modelling the flash checksum job.

## Summary of Changes
`lle_engine_run --sy-service-feed`, `runner/sy_service_feed.rs`, addresses in the `--trace-sy-store` report, D1085, [sy-pitch-entry-feed](../docs/research/sy-pitch-entry-feed.md). Result: no writer; the voice reads slot 0, which stays zero.
