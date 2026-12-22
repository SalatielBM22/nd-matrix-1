---
# ns4-58nt
title: DSoundman note truth set and picture-proposing key detector
status: completed
type: task
created_at: 2026-12-22T07:07:57Z
updated_at: 2026-12-22T07:07:57Z
parent: ns4-trkb
---

## Context
The video key detector was measured on 58 + 61 notes of two videos, partly labelled from Transkun pitches. No public MIDI plus audio recording of the keyboard was found.

## Higher Goal
Note lists from hardware videos, so the emulator can be compared with the real keyboard.

## Acceptance Criteria
- [x] About 300 notes from several DSoundman clips, labelled from the picture only, one whole video held out, program recorded
- [x] Current detector scored: exact pitch and +-1 semitone at 100 ms, errors split into audio missed, video rejected, geometry wrong
- [x] A key-edge detector independent of audio and a combiner scored leave-one-video-out
- [x] Sample counts, intervals and the shared-cue bias in `docs/research/video-key-detector.md` s10

## Out of Scope
Default changes in `video_ref`; downloads; sending frames to any service; an untouched test video and a second labeller.

## Summary of Changes
330 notes in 9 windows of 4 videos (`data/key_truth_v2.json`), `tools/key_edge.py`, `key_combine.py`, `key_ds.py`, `key_ds_score.py`, `key_ds_eval.py`, derived data in `data/key_ds/`. On the whole set the combiner scores F1 0.736 against 0.237 for the fingertip rule on `audio_notes`; on piano programs Transkun alone (0.946) is still better. The held-out video is not a clean test for the new detector: its first version was seen scoring 0 there before the rewrite.
