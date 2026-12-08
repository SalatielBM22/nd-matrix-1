---
# ns4-a7cq
title: 'audio_compare: generic two-render comparison tool (lag, level, null, spectrum, envelope)'
status: completed
type: task
created_at: 2026-11-28T00:00:00Z
updated_at: 2026-11-28T00:00:00Z
parent: ns4-trkb
---

## Context
Making the fast engines (HLE organ, piano, synth, sample, FX) match the exact LLE render and the real keyboard needs one measurement for every fix. `tools/emu_vs_hw.py` ranks hardware clips in Python and `piano_decay.py` measures partial T60, but nothing scores two arbitrary renders sample-accurately and in batch.

## Higher Goal
Every fast-engine change ships a before/after number from the same tool, so "matches the LLE render" becomes a checked claim ([evidence-over-claims](../.agents/rules/evidence-over-claims.md)).

## Acceptance Criteria
- [x] `crates/nord-tools` bin `audio_compare` plus a tested library module `audio_compare/`
- [x] WAV f32 / i16, mono or stereo, same rate; lengths differing are reported and trimmed
- [x] Bounded cross-correlation alignment reports the lag; level difference (RMS, peak), null depth after best gain, per-band (octave or third-octave) mean and worst error, attack time and T60 per note segment
- [x] Text and JSON output; pass/fail verdict against command-line thresholds with documented `ASSUMED` defaults
- [x] Silence (both, one side), lengths, clipping, non-finite and denormal samples never give NaN or inf
- [x] `--batch` manifest: one table plus a machine-readable summary sorted by worst error
- [x] Deterministic: no threads, fixed FFT size and window, rounded JSON; golden digest test
- [x] Tests with synthetic signals only; spec `docs/specs/audio-compare.md` linked from `docs/specs/README.md`

## Out of Scope
Sub-sample alignment, drift correction, perceptual loudness, any Nord, piano or LLE specific logic, and tuning the thresholds against hardware.

## Summary of Changes
New `crates/nord-tools/src/audio_compare/` (signal, align, level, spectrum, envelope, notes, segments, verdict, config, compare, json, text, files, batch, cli), bin `audio_compare`, spec `docs/specs/audio-compare.md`, README and ROADMAP entries. Reuses `wav_io` and `band_response::fft`.
