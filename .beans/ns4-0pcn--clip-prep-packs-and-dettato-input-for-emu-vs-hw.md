---
# ns4-0pcn
title: Clip prep packs and Dettato input for emu_vs_hw
status: completed
type: task
priority: normal
created_at: 2026-12-19T01:47:04Z
updated_at: 2026-12-19T02:03:14Z
---


## Context
Transcribed notes mislead on arp, pattern and organ clips (docs/research/dettato-trial.md; D113; synth-transcription-muscriptor.md).

## Higher Goal
Honest per-clip emulator-vs-hardware gaps that do not depend on one note source.

## Acceptance Criteria
- [x] tools/dettato_events.py and --events-from dettato:DIR with velocity options
- [x] tools/clip_prep.py packs (type, key intervals, consensus, flags) and range report
- [x] tools/clip_metrics.py note-independent metrics for arp clips
- [x] Measured on Boxxx, Dual Gates, Vox, B3 Shade; doc with Implications and Follow-ups

## Out of Scope
Any default or audio change; committing audio, MIDI or weights.

## Summary of Changes
- `tools/dettato_events.py`, `tools/clip_prep.py`, `tools/clip_metrics.py` with tests; `emu_vs_hw.py --events-from dettato:DIR --dettato-velocity`.
- `docs/research/clip-prep.md`, `data/clip_prep_results.json`, OQ62. No default or audio change.
