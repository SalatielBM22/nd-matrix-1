---
# ns4-rzzd
title: Flip the B3 key taper to default (second LLE batch)
status: completed
type: task
created_at: 2026-12-22T12:19:33Z
updated_at: 2026-12-22T12:19:33Z
---

## Context
Second batch of the owner's ask (2026-12-22) to flip LLE-validated opt-ins to the core default: D1122, D1145, D1147, D1149, which landed after ns4-ct9r was measured.

## Higher Goal
The default render follows the firmware wherever that does not make the comparison with the hardware worse.

## Acceptance Criteria
- [x] D22 guard per switch: 17 clips, hardware segments, 384-program sweep
- [x] Only the passing switch flipped, with an opt-out
- [x] Unit test that fails without the change
- [x] Specs, ROADMAP and a decision record updated

## Out of Scope
PR 1152; plugin defaults for switches that need the OS update file; merging before the owner has seen the numbers.

## Summary of Changes
- The B3 key taper is on wherever NS4_WAVE_TABLES names a readable OS update file; --b3-key-weights off and --legacy-all opt out.
- Clean drive, sample pitch and FM Unison stay opt-in.
