---
# ns4-by4f
title: 'OQ20: trace the 11.7 dB of native --piano-slew-fw against the LLE SMP lane'
status: completed
type: task
created_at: 2026-12-21T00:34:51Z
updated_at: 2026-12-21T00:34:51Z
---

## Context
PR 992 measured native --piano-slew-fw 11.6-11.7 dB under the LLE SMP lane.

## Higher Goal
Piano level parity with the LLE.

## Acceptance Criteria
- [x] Cause attributed with a failing-first test
- [x] Opt-in --piano-smp-ring, no default change
- [x] Data, note, decision D358

## Out of Scope
The 0.4-0.5 dB residual; the ring-to-host +5 dB.

## Summary of Changes
New opt-in flag, research note, data JSON, D358.
