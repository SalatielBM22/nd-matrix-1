---
# ns4-rmt1
title: 'Audio-thread allocation when a firmware preset toggles the FX rate match (#654, #691)'
status: completed
type: bug
priority: normal
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context
Toggling `fx_rate_match` from the firmware panel built or freed 14 converters and their sinc tables inside the audio callback.

## Higher Goal
No allocation or lazy initialisation on the audio thread.

## Acceptance Criteria
- [x] Switching off and on makes 0 allocator calls.
- [x] A restored converter renders like a new one.

## Out of Scope
Reverb and FX stage reservation (ns4-wcb1, D480).

## Summary of Changes
Converters are parked and reset instead of rebuilt. D481.
