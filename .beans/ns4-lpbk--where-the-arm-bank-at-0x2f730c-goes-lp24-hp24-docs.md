---
# ns4-lpbk
title: 'LP24 / HP24 amp words and the destinations of the bank 0x2f730c'
status: completed
type: task
priority: normal
created_at: 2026-12-22T16:00:00Z
updated_at: 2026-12-22T16:00:00Z
---

## Context
The roadmap asked for the `LP24` / `HP24` amp words as the consumer of the bank `0x2f730c`.

## Higher Goal
The native Rust core matches the firmware, with the LLE as oracle.

## Acceptance Criteria
- [x] Destinations of the tables built from `0x2f730c` found (harness boot)
- [x] Stale claims that `LP24` / `HP24` cannot be run or come from that bank corrected

## Out of Scope
The A:25 hardware clip. The PNO core 2 / ORG stage that reads the tables.

## Summary of Changes
- `tools/arm_biquad_bank_dest.py` and test; `docs/research/fx-eq-words.md` s5 and linked docs.
