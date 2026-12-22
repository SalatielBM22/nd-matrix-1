---
# ns4-fso1
title: 'Organ: full-sound gaps against the LLE (colour, release, level)'
status: todo
type: task
priority: normal
created_at: 2026-12-22T12:00:00Z
updated_at: 2026-12-22T12:00:00Z
parent: ns4-lle1
---

## Context
[native-vs-lle-full-sound](../docs/research/native-vs-lle-full-sound.md) (2026-12-22): 20 organ programs leave the limits with their effects off. Native minus LLE, EMPIRICAL, per program in [the CSV](../docs/research/data/native-vs-lle-full-sound.csv).

| What | Value |
|---|---|
| Dry colour, organ-only median | 10.6 dB (includes the unattributed 9 to 18 kHz band, section 3 of the doc) |
| Release | the LLE holds about 25 ms longer after note off |
| Level against the census median | +2.4 dB; Windhoek B3 II +8.5, B3 Shade +7.2, B3 Praise Split -4.9 |
| Colour outliers | Windhoek B3 II 22.1, B3 Dual Samba 18.8, The Gospel II 16.3, B3 Praise Split 15.8 |
| Amp on Windhoek B3 II | mod 2 and amp add 4.9 dB more natively than in the LLE |

## Higher Goal
The native organ matches the firmware in full sound.

## Acceptance Criteria
- [ ] The release difference is explained or matched behind an opt-in flag
- [ ] The level and colour outliers have a named cause

## Out of Scope
The swell law (`--firmware-swell-law` already matches the LLE).

## Summary of Changes
None yet.
