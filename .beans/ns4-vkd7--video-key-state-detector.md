---
# ns4-vkd7
title: Video key-state detector
status: in-progress
type: task
created_at: 2026-12-21T14:00:00Z
updated_at: 2026-12-21T14:00:00Z
parent: ns4-trkb
---

## Context
Hardware clips come from internet videos (the owner has no Nord Stage 4). The note lists used to replay them come from piano transcribers that mis-hear synths and organs, so the hardware-vs-emulator comparisons play wrong notes. `tools/key_vision.py` + `video_ref.py notes` read fingertips but its quality was never measured (the confirmed set is its own output) and its geometry is hand-measured for one camera. Related older bean: ns4-rh3z (pressed vs resting, per-video calibration).

## Higher Goal
Correct note lists for hardware clips, including new videos, read from the keys the player presses, cross-checked with the audio.

## Acceptance Criteria
- [x] Hand-labelled truth set (>= 55 notes, 3 windows, 2 videos) as derived numbers + scoring tool; baseline precision/recall at 0 and +-1 semitone and onset error
- [ ] High-rate sampling only around audio onsets; effect on the baseline
- [ ] Key press detection (change against a hand-free reference) instead of fingertip presence; effect on the baseline
- [ ] Automatic keyboard calibration per video with manual-crop fallback and a synthetic-image test; reproduces the hand geometry on `_zksT69H30c`, works on `z0UQuhlwkWI`
- [ ] Cross-check design (audio or spectral template proposes pitches, video names the key) and a calibration protocol for a second judge, in docs/research/video-key-detector.md
- [ ] Tests for every new source file; checks in AGENTS.md pass

## Out of Scope
Installing or downloading any model or video (MediaPipe, others); sending frames to any external service; running the agy/Gemini calibration; editing `tools/template_transcribe.py`; any audio default change; velocity estimation.

## Summary of Changes
(filled in at the end)
