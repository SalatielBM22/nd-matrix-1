---
# ns4-lsl1
title: 'Audio-thread allocation when the firmware Leslie is switched on or restored by reset() (#654, #691)'
status: completed
type: bug
priority: normal
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context
With `leslie_firmware` on, loading the option and `reset()` (D442) built two `FwLeslie` processors inside the audio callback.

## Higher Goal
No allocation or lazy initialisation on the audio thread.

## Acceptance Criteria
- [x] Switching it on and resetting make 0 allocator calls (test fails without the fix).
- [x] A rebooted processor renders like a new one.

## Out of Scope
The OS update file read of the opt-in organ processors when first switched on.

## Summary of Changes
Reserved, parked and rebooted in place. D483.
