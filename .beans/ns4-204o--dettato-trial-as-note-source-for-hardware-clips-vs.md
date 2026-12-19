---
# ns4-204o
title: Dettato trial as note source for hardware clips (vs Transkun)
status: completed
type: task
priority: normal
created_at: 2026-12-19T00:17:17Z
updated_at: 2026-12-19T00:56:35Z
---


## Context
emu_vs_hw.py replays Transkun notes (piano only) against hardware clips; fails on organ+synth+drums. Dettato (Apache-2.0, 20M params) is a multi-instrument audio-to-MIDI transcriber.

## Higher Goal
Trustworthy note sources for per-program emulator-vs-hardware gap measurements.

## Acceptance Criteria
- [x] Dettato installed isolated in .reference/dettato-trial (venv, pinned, weight hashes)
- [x] Onset F1 (50 ms) vs the 87 confirmed Boxxx notes, Dettato vs Transkun
- [x] Track attribution and emu_vs_hw score per segment
- [x] docs/research/dettato-trial.md with Implications and Follow-ups

## Out of Scope
Changing any default or core audio; committing audio, video, weights or MIDI.

## Summary of Changes
- `docs/research/dettato-trial.md`: install record (commit, weight revisions and SHA-256), Boxxx onset F1 against the 87 confirmed notes, per-clip agreement, track attribution and render scores for 14 clips, verdict (not adopted as the default; second opinion for organ and mixed clips).
- `docs/research/data/dettato_trial_results.json`, `dettato_events_z0UQuhlwkWI.json`: numbers and note lists only.
- `docs/OPEN-QUESTIONS.md`: OQ60 (note source per engine, needs organ or synth ground truth).
- No tool, default or audio change: the adoption rule (add `--events-from dettato:`) was not met.
