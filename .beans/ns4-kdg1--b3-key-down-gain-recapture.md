---
# ns4-kdg1
title: 'B3 key tables recaptured with the firmware key-down gain; STAGE_FIT removed'
status: completed
type: bug
priority: normal
created_at: 2026-12-22T15:30:00Z
updated_at: 2026-12-22T15:30:00Z
---

## Context
The ARM capture scripts passed the velocity (100) in the gain register of the key-down `0xC00BF890`; the real note-on path passes 256. Every B3 weight of the opt-in `--b3-processor on` stage was 100 / 256 of the firmware's, and `STAGE_FIT = 1.76` hid it.

## Higher Goal
The opt-in firmware stage matches the firmware, with the LLE as oracle.

## Acceptance Criteria
- [x] Capture scripts call model 0 with the real arguments (one tested helper)
- [x] B3 tables, chord goldens and line goldens regenerated from the oracle
- [x] `G = phi(S)` follows the ARM up to 511/512
- [x] `STAGE_FIT` removed; single keys within 0.8 dB of the tail path
- [x] Defaults and `render_hash` unchanged

## Out of Scope
B3 Bass tables (the real path calls other items, OQ90); re-running the `organ_b3` clip (needs the recording).

## Summary of Changes
`tools/organ_b3_pass.keydown_args`; recaptured `b3-*.csv`; `b3_fw_keys::phi` knots; `STAGE_FIT` removed; [organ-keydown-gain](../docs/research/organ-keydown-gain.md); D1182.
