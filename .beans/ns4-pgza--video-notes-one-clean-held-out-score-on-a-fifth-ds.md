---
# ns4-pgza
title: 'Video notes: one clean held-out score on a fifth DSoundman clip'
status: in-progress
type: task
created_at: 2026-12-22T14:09:32Z
updated_at: 2026-12-22T14:09:32Z
---

## Context
PR #1136 added a picture-based note detector (tools/key_edge.py, tools/key_combine.py). Its held-out video was seen before the detector was rewritten, so no clean test exists (D1136: no default changes until there is one).

## Higher Goal
Know how well note lists read from hardware videos match the keys really pressed, before they are used to compare the emulator with the Nord Stage 4.

## Acceptance Criteria
- [ ] 80 to 150 notes of an unused DSoundman video labelled from the picture and frozen before any detector or transcriber output is read
- [ ] Detectors run unchanged; combiner trained on the four earlier videos only
- [ ] Score with sample counts and intervals in docs/research/video-key-detector.md
- [ ] Tests for new code; AGENTS.md checks pass

## Out of Scope
Any threshold, feature or rule change; editing key_truth_v2.json; default changes in video_ref.

## Summary of Changes
