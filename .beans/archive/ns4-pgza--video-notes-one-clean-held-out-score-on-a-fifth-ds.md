---
# ns4-pgza
title: 'Video notes: one clean held-out score on a fifth DSoundman clip'
status: completed
type: task
priority: normal
created_at: 2026-12-22T14:09:32Z
updated_at: 2026-12-22T15:29:09Z
---

## Context
PR #1136 added a picture-based note detector (tools/key_edge.py, tools/key_combine.py). Its held-out video was seen before the detector was rewritten, so no clean test exists (D1136: no default changes until there is one).

## Higher Goal
Know how well note lists read from hardware videos match the keys really pressed, before they are used to compare the emulator with the Nord Stage 4.

## Acceptance Criteria
- [x] 80 to 150 notes of an unused DSoundman video labelled from the picture and frozen before any detector or transcriber output is read
- [x] Detectors run unchanged; combiner trained on the four earlier videos only
- [x] Score with sample counts and intervals in docs/research/video-key-detector.md
- [x] Tests for new code; AGENTS.md checks pass

## Out of Scope
Any threshold, feature or rule change; editing key_truth_v2.json or key_truth_heldout.json; default changes in video_ref.

## Summary of Changes

- Labelled 125 notes in 6 windows of `OWQHkuJNDQ4` from the picture and committed them before any detector ran (`docs/research/data/key_truth_ds_heldout.json`).
- `tools/key_ds_heldout.py` scores them with the combiner trained on the four earlier videos; `key_ds_eval.report` gained a `train` argument. No threshold, feature or rule changed.
- Score in `docs/research/video-key-detector.md` s10.8: `combined_all` F1 0.769, Transkun 0.786, 12 synth notes, no organ.
- Checks: all pass except `test_macos_pkg_component_preinstall_scripts_remove_legacy_bundles`, which asserts POSIX mode bits and fails on Windows (untouched by this change).
