---
# ns4-pc65
title: 'Organ: find the consumer of the B3 percussion block and confirm the word roles'
status: completed
type: task
created_at: 2026-12-21T00:00:00Z
updated_at: 2026-12-21T00:00:00Z
---

## Context
D289 found the B3 processor ignoring the percussion words; ROADMAP asked for their consumer.

## Higher Goal
Native percussion that matches the firmware.

## Acceptance Criteria
- [x] Consumer found by LLE watch and listing
- [x] Each word poked and its effect measured
- [x] Native law compared; opt-in law with a failing-first test, default off, `render_hash` unchanged

## Out of Scope
Default flip, Poly percussion, hardware clip, role of `0xB44CB`.

## Summary of Changes
The consumer is `0x121E2B`; the envelope must be charged. `--b3-percussion-envelope on` added (D465).
