---
# ns4-t7sy
title: Template transcription of synth clips (emulator voice as dictionary)
status: completed
type: task
created_at: 2026-12-21T15:50:00Z
updated_at: 2026-12-21T15:50:00Z
---

## Context
Transkun recall on synth clips is 0.14 to 0.25 and MuScriptor does not beat it, so the hardware-vs-emulator guard clips (D22) replay wrong notes. The organ template source (ns4-v5wf) beat Transkun on the gap score.

## Higher Goal
A trustworthy note source for synth hardware clips, or a recorded negative result.

## Acceptance Criteria
- [x] `template_transcribe.py` works for synth programs (arp off, layers through the whole program, nuisance columns, `SYNTH` preset tuned on one excluded clip)
- [x] Scored against the video-confirmed notes of Horizon Whl, Leaky Stabs II, Grand Pad, Boxxx (onset F1 at 50 / 100 ms with and without pitch, key / class / time coverage) beside Transkun, Dettato, committed MuScriptor numbers
- [x] Union and intersection with Transkun
- [x] Circularity control (same voice, other voice) and the confirmed-note cross-check
- [x] Opt-in `--events-from` source only if it beats Transkun beyond the bootstrap: it does not, so none was added (D377)

## Out of Scope
Any audio default, D22 / D136, re-scoring the guard clips, new MuScriptor runs, the octave replay of octave-shifted programs.

## Summary of Changes
`tools/template_transcribe.py` (`Config`, `SYNTH`, resample, whitening, nuisance), `tools/template_synth.py`, `tools/note_onset_eval.py`, `tools/synth_template_eval.py`, `tools/synth_template_control.py`, their tests, `docs/research/synth-template-transcription.md`, `docs/research/data/synth_template_*.json`, five `events_zksT69_*_video_confirmed.json`, D377. Result: template mean onset F1 (100 ms, pitch) 0.158 against 0.204 for Transkun; no option added.
