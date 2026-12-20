---
# ns4-mnl1
title: 'Synth and FX manual audit fixes: sample preset, sample dynamics, unison, PSTICK, octave, Ring Mod, CHORALE, vibrato, EQ'
status: completed
type: task
priority: normal
created_at: 2026-12-19T09:00:00Z
updated_at: 2026-12-19T12:00:00Z
---

## Context
A manual-vs-code audit (Synth printed p.27-38, Effects p.49-53) found divergences between the panel, the engine and the specs.

## Higher Goal
The panel and engine behave as the manual describes; code and specs agree.

## Acceptance Criteria
- [x] Sample load applies the sample preset; KEEP EDITS (Waveform held) skips it
- [x] Natural / No Dyn / Fast Atk reach the engine (ASSUMED rules)
- [x] Unison blends detuned panned copies in Samples mode (FM still open, G04)
- [x] PSTICK and PSTICK/RNG are per layer
- [x] Octave buttons: one octave on a whole-keyboard layer, spec and code agree
- [x] Mod 1 Ring Mod RATE is a 20 Hz to 2 kHz carrier
- [x] Reverb CHORALE combines with BRIGHT / DARK
- [x] Vibrato Amount uses the 92 cent law everywhere
- [x] Amp EQ knob is +-15 dB
- [~] OSC CTRL on WAVE (live knob done) and PURE pulses (load path open, OQ63)
- [x] Spec housekeeping: TO ROTARY, G20, G28 (G28 was NOT fixed, now is)

## Out of Scope
Firmware evidence for the preset values, the dynamics rules and the per-zone octave limits (cloud session without `.reference/`).

## Summary of Changes
See the pull request. Every new constant carries an ASSUMED tag with what would confirm it.

## Review follow-up (manual v1.6X review of PR 965)

- Ring Mod RATE now follows the firmware table `RM_RATE_128` (about 1.2 Hz to 1.4 kHz, scale ASSUMED).
- Sample preset clears `filter_on`; Amp values and 5.5 Hz vibrato stay ASSUMED stand-ins (the manual says per-sample).
- Sample dynamics: notes say the constants have no source; `kSmpDynamic` check needs the factory bank.
- PSTICK range steps along `1, 2, 3, 4, 5, 7, 10, 12`; spec no longer says VERIFIED (manual) for the range.
- Octave Up never lowers a loaded +2 layer; zone limit 3 is ASSUMED (firmware `-6..6`).
- Unison comments mark the FM gap and the Sample stand-in; vibrato comment refreshed.
- Still open: plugin `mod1_rate` is 0.1..20 Hz; PSTICK inverted entries; FM unison.
