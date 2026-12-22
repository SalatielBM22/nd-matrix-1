---
# ns4-fsy1
title: 'Synth: largest full-sound gaps against the LLE (level, colour, unison width)'
status: todo
type: task
priority: high
created_at: 2026-12-22T12:00:00Z
updated_at: 2026-12-22T12:00:00Z
parent: ns4-lle1
---

## Context
[native-vs-lle-full-sound](../docs/research/native-vs-lle-full-sound.md) (2026-12-22): 115 synth-only and 43 piano plus synth factory programs leave the limits with their effects off. Synth-only dry colour median 10.8 dB. Native minus LLE, EMPIRICAL, per program in [the CSV](../docs/research/data/native-vs-lle-full-sound.csv).

| What | Programs (dB) |
|---|---|
| Native far quieter | Dramatic Opening -44.8, Glow Chords Whl -32.8, 70s CP Strings -32.1 (synth A), Super Org Punch -30.1, Short Chords -26.0, TapePiano AT -22.6, Time Warp Saw -22.4, Danceflr Peak MW -20.4, ZigZag Arp J3 -19.1 |
| Native far louder | Burning Lead +14.1, Aeon Pad Whl +12.7, Scream Lead AT +12.6 |
| Colour | Scream Lead AT 38.8 (dry), Synth Clarinet 37.0, Wooden Queen 29.7, TapePiano AT 29.6, Burning Lead 26.6 (dry) |
| Width | with unison on, 36 of 70 synth-only programs are over 10 dB narrower natively; without unison 6 of 45 (`ns4-om1b`, `ns4-dxud`) |
| Sustain pedal | the LLE holds synth and sample notes under `CC 64` (+10.8 to +14.1 dB of tail), the default does not (`ns4-zyx9`) |

## Higher Goal
The native synth matches the firmware in full sound.

## Acceptance Criteria
- [ ] Each quiet program above has a named cause, fixed or behind an opt-in flag
- [ ] The colour outliers have a named cause
- [ ] `tools/lle_full_census.py` rerun on the touched programs shows the gap closing

## Out of Scope
FX, bus and master level (no fault found there).

## Summary of Changes
None yet.
