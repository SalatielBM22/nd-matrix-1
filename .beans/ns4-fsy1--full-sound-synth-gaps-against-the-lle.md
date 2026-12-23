---
# ns4-fsy1
title: 'Synth: largest full-sound gaps against the LLE (level, colour, unison width)'
status: todo
type: task
priority: high
created_at: 2026-12-22T12:00:00Z
updated_at: 2026-12-23T00:00:00Z
parent: ns4-lle1
---

## Context
[native-vs-lle-full-sound](../docs/research/native-vs-lle-full-sound.md) (2026-12-22): 115 synth-only and 43 piano plus synth programs are already over a limit with effects off; 66 of 114 and 30 of 43 also have an effect share over a limit. Synth-only median colour 10.8 dB with effects off. Native minus LLE, EMPIRICAL, per program in [the CSV](../docs/research/data/native-vs-lle-full-sound.csv). Values below are with effects off; the value with effects on is in brackets.

| What | Programs (dB) |
|---|---|
| Native far quieter | Dramatic Opening -47.8 [-44.8], TapePiano AT -40.0 [-22.6], Glow Chords Whl -34.0 [-32.8], 70s CP Strings -28.7 [-32.1] (synth A), Super Org Punch -28.4 [-30.1], Dance Lead -24.1 [-8.0], Short Chords -24.0 [-26.0], ZigZag Arp J3 -21.0 [-19.1], Danceflr Peak MW -20.6 [-20.4], Time Warp Saw -13.5 [-22.4] |
| Native far louder | Aeon Pad Whl +11.3 [+12.7], Burning Lead +8.1 [+14.1] |
| Colour | Scream Lead AT 38.8 [27.9], Synth Clarinet 36.5 [37.0], Wooden Queen 29.0 [29.7], TapePiano AT 28.8 [29.6], Dramatic Opening 27.8 [28.8], Burning Lead 26.6 [23.4] |
| Width, effects off | with unison on, 36 of 70 synth-only programs are over 10 dB narrower natively; without unison 6 of 45 (`ns4-om1b`, `ns4-dxud`) |
| Sustain pedal | the LLE holds synth and sample notes under `CC 64` (+10.8 to +14.1 dB of tail), the default does not (`ns4-zyx9`) |

Scream Lead AT is louder natively only with effects on (-4.9 [+12.6]); see `ns4-ffx1`.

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

2026-12-23: #1233 found that the oracle runs the FX core units at half the firmware call rate ([fx-same-input](../docs/research/fx-same-input.md) s6), so the bracketed effects-on values are not evidence for EQ, modulation or time effects (Time Warp Saw among them). The effects-off gaps are still unexplained. The app and plugin hold `CC 64` by the program bit (`ns4-zyx9`).
