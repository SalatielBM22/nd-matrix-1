---
# ns4-o9kr
title: 'B3 Old Forest: fast engine against exact LLE null test'
status: completed
type: task
priority: normal
created_at: 2026-11-29T06:04:02Z
updated_at: 2026-11-29T13:39:55Z
parent: ns4-lle1
blocked_by:
    - ns4-gqyu
---

## Context

The organ path already renders audibly through the exact LLE with `--boot-log --volume` (`B3 Old Forest`: 7,230 non-zero frames, 0.099016 / 0.014963, [lle4-live-audio](docs/research/lle4-live-audio.md)), independent of the piano library. No fast-versus-exact comparison exists for it ([a52-end-to-end](docs/research/a52-end-to-end.md) Follow-up 3).

## Higher Goal

The first real fast-versus-exact error numbers, without waiting for the piano break.

## Acceptance Criteria

- [x] Same MIDI rendered by `ns4 render-patch` and `lle_engine_run`, resampled to one rate
- [x] `wav_stats` / `audio_compare` numbers and the reproducing commands recorded in `docs/research/lle4-live-audio.md` section 6
- [x] Differences named and tagged EMPIRICAL / ASSUMED

## Out of Scope

- Piano programs.

## Summary of Changes

Recorded a matched 60/100 note (tick 2,000-5,000) comparison. After resampling the exact LLE WAV to 48 kHz, audio_compare reports a 23.654 dB RMS gap, -2.655 dB null depth, 31.293 dB mean absolute band difference, and a failed T60 check. The exact output is mono and much quieter, with no measurable decay tail in this render window; causes remain open.
