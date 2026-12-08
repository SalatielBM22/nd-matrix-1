---
# ns4-skwm
title: Re-measure treble excess vs LLE and evaluate wavetable firmware bank default
status: completed
type: task
priority: normal
created_at: 2026-12-08T13:43:39Z
updated_at: 2026-12-08T14:40:02Z
---

## Context

audio-remaining rows 23 and 20 (D215, D220, D127). D215 reported the common treble excess gone on main against --firmware-all and six Part A clips, and D127 made the 46-table firmware WAVE bank the default when NS4_WAVE_TABLES is set (12 factory programs).

## Higher Goal

Re-measure the treble excess per engine on current main against the LLE (and oracle/native), and decide with evidence whether the wavetable firmware bank can stay the default when NS4_WAVE_TABLES is set.

## Acceptance Criteria

- [x] Per-engine spectrum table comparing current main native against LLE (and firmware-all)
- [x] Evidence-based evaluation and recommendation on the wavetable firmware bank default (12 programs) when NS4_WAVE_TABLES is set
- [x] Unit tests for any new analysis/helpers; no firmware tables committed
- [x] Docs (research note, audio-remaining, DECISIONS.md, ROADMAP.md) updated and all quality gates pass

## Out of Scope

- Default flips without owner approval
- FX core 2 / Vox residual, Leslie CPU, Vox default, SY pitch entry e

## Summary of Changes

- Re-measured 384-program program_rank (non-organ within 0.13 dB in 2..20 kHz, organ -2.33 dB after D292) and 6 Part A hardware clips (emu_vs_hw.py).
- Added --capture-tap to tools/arm_dsp_live.py (+ test) and tools/lle_band_compare.py (+ 4 tests) to measure native vs LLE spectra across Organ (B3, Pipe, Vox), Piano (SMP0 ring), Synth Analog (Smooth Lead), and 6 sounding Synth Wavetable programs.
- Evaluated all 13 factory Wavetable programs (15 enabled layers): 0 clipped, 0 silent; vs PNO2 LLE, mean |treble diff| improves 8.3 -> 7.3 dB while third-octave shape is 12.5 vs 10.9 dB due to ASSUMED P-block ratios/weights. Recommended keeping D127 as-is (user-opt-in when NS4_WAVE_TABLES is set, proposed).
- Recorded findings in docs/research/treble-and-wavetable-lle.md, docs/DECISIONS.md (D303), and docs/research/audio-remaining.md (rows 20, 23).
