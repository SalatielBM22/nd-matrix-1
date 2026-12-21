---
# ns4-vkdh
title: Key detector held-out truth set
status: completed
type: task
created_at: 2026-12-21T18:00:00Z
updated_at: 2026-12-21T18:00:00Z
parent: ns4-trkb
---

## Context
The video key-state numbers (D378, ns4-vkd7) are in-sample: 58 notes, and pitches taken from an audio transcriber.

## Higher Goal
Know how well the current detectors do on passages that played no part in choosing them.

## Acceptance Criteria
- [x] At least 3 new non-overlapping windows with a left-hand passage, about 60 notes, labelled from frames before any detector ran on them
- [x] Separate truth file plus the derived audio events and landmarks needed to rescore
- [x] Current detectors run unchanged; precision and recall at 0 and +-1 with Wilson 95% intervals next to in-sample
- [ ] A held-out window from the second video's camera angle (white-key presses not readable there)

## Out of Scope
Retuning, threshold or default changes; `key_eval.py` / `key_vision.py` edits; new downloads; external judges.

## Summary of Changes
- `docs/research/data/key_truth_heldout.json` (61 notes, 5 windows), `key_audio/ho_*`, `key_hands/ho_*`, `key_eval_heldout_results.json`, `tools/tests/test_key_heldout.py`.
- `docs/research/video-key-detector.md` s8, D435.
