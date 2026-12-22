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
[native-vs-lle-full-sound](../docs/research/native-vs-lle-full-sound.md) (2026-12-22): 20 organ programs are already over a limit with effects off; 6 of them also have an effect share over a limit. Native minus LLE, EMPIRICAL, per program in [the CSV](../docs/research/data/native-vs-lle-full-sound.csv). Values below are with effects off; the value with effects on is in brackets.

| What | Value |
|---|---|
| Colour, median of 23 organ-only programs | 10.6 dB [10.2] (includes the unattributed 9 to 18 kHz band, section 3 of the doc) |
| Level against the census median, same 23 | +2.3 dB [+2.3] |
| Release | tail median -28.3 dB [+1.0]: the LLE holds about 25 ms longer after note off |
| Colour outliers | Tiny Transistor 22.2 [8.4], B3 Dual Samba 20.0 [18.8], Farfisa II 18.1 [10.2], The Gospel II 16.5 [16.3], B3 Praise Split 15.7 [15.8] |
| Level outliers | B3 70s Rock +6.8 [-2.0], B3 Shade +6.8 [+7.1], Ready ta Scream +6.1 [+6.2], B3 Squabble -5.5 [-5.6], B3 Praise Split -5.0 [-5.0] |

Windhoek B3 II is mostly an effects-on gap (colour 5.7 [22.1], level +3.4 [+8.5]); it is tracked with the other effect candidates in `ns4-ffx1`.

## Higher Goal
The native organ matches the firmware in full sound.

## Acceptance Criteria
- [ ] The release difference is explained or matched behind an opt-in flag
- [ ] The level and colour outliers have a named cause

## Out of Scope
The swell law (`--firmware-swell-law` already matches the LLE).

## Summary of Changes
None yet.
