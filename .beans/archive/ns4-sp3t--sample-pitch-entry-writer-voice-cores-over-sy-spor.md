---
# ns4-sp3t
title: 'Sample pitch entry writer: the voice cores over the SY serial port 3 (opt-in link)'
status: completed
type: task
priority: normal
created_at: 2026-12-22T00:00:00Z
updated_at: 2026-12-22T00:00:00Z
---

## Context
OQ22 and `audio-remaining` row 2: no writer of the Sample pitch entry `e` (`DM(0x9354A + voice)`) was known after twelve hunts, which watched the ARM link, SY stores and the external-port DMA.

## Higher Goal
The native core matches the firmware: the pitch of a sample voice comes from firmware, not from a fitted entry.

## Acceptance Criteria
- [x] Writer identified: the synth voice cores, received by the SY's serial port 3 DMA
- [x] Verified on the oracle and in an LLE run (values bit exact, two frames per SY interrupt, native pitch)
- [x] Opt-in LLE link `--sy-pitch-link`; `--sample-pitch fw` uses `e = FPACK(word(key))`; defaults unchanged
- [x] Research note, specs, OQ22 and audit row updated

## Out of Scope
Making the link or one SY interrupt per pass the LLE default; bend and vibrato through `e` in the native engine; board wiring confirmation.

## Summary of Changes
See [sy-pitch-sport3](../../docs/research/sy-pitch-sport3.md). `nord-lle::fw_route::sy_pitch`, `sinc::step_join::entry_for_key`, `BusNode::set_isrs_per_pass`.
