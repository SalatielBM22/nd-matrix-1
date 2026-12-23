---
# ns4-ffx1
title: 'FX: attribute the effect-share outliers of the full-sound census'
status: in-progress
type: task
priority: high
created_at: 2026-12-22T17:00:00Z
updated_at: 2026-12-22T17:00:00Z
parent: ns4-lle1
---

## Context
[native-vs-lle-full-sound](../docs/research/native-vs-lle-full-sound.md) (2026-12-22), section 4.4: 122 of 244 non-piano programs whose effects-off render already differs also have an effect share over a limit. The census cannot tell an effect fault from a matching effect fed a different source. EMPIRICAL, per program in [the CSV](../docs/research/data/native-vs-lle-full-sound.csv) (`fx_*`).

| Candidate | Effect share dB | Effects off gap dB |
|---|---|---|
| Vintage Strings level | +19.4 | -2.2 |
| Scream Lead AT level | +17.4 | -4.9 |
| TapePiano AT level | +17.4 | -40.0 |
| Jazz Guitar II colour | 17.2 | 7.8 |
| Tiny Transistor colour | 17.0 | 22.2 |
| Windhoek B3 II level | +4.9 | +3.4 |

Level is relative to the median, so a constant bus or master error is also untested.

## Higher Goal
The native FX, bus and master level path matches the firmware.

## Acceptance Criteria
- [x] Each candidate is run with one same input signal into the native and LLE FX chains (one-source programs; [fx-same-input](../docs/research/fx-same-input.md))
- [x] Faults found are fixed or tracked, and matching chains are recorded as such
- [ ] An absolute level reference for the LLE host buffer, or a statement that none exists

## Out of Scope
Synth, organ, sample and piano sources.

## Summary of Changes
- Same-input harness `fx_same_input` and `tools/lle_fx_same_input.py`: 95 of 156 programs within limits before the drive fix.
- Clean drive input scale 0.5 (D1198), on by default (D1208, owner); 95 of 156 with D1152 also in.
- `Time Warp Saw`: no native fault shown; the oracle runs the FX core units at half the firmware call rate (`ns4-fxpr`, `tools/lle_fx_call_rate.py`).
- Open: `Twin` / `JC` voicings (`ns4-4p0s`).
