---
# ns4-fe16
title: 'Video notes: why the shipped skin mask marks most keys on warm-lit clips'
status: completed
type: task
created_at: 2026-12-22T16:38:11Z
updated_at: 2026-12-22T16:38:11Z
parent: ns4-trkb
---

## Context
Research video-key-detector s10.8: the shipped fingertip check confirms every audio event on OWQHkuJNDQ4.

## Higher Goal
Know when the video check of `detect_played_notes` can be used.

## Acceptance Criteria
- [x] Cause shown with numbers on every clip that has a truth file
- [x] Fix with a unit test, or a written reason not to change the default

## Out of Scope
Editing truth files; a new detector.

## Summary of Changes
Warm-lit white keys pass the absolute RGB skin limits, `fingertips` marks a key every 10 px of a flat mask, and the default crop misses the DSoundman keys (video-key-detector s10.9). Colour rule unchanged: no independent score for a new limit. `detect_played_notes` reports `video_check` and `video_ref.py notes` warns when a median frame marks more than 10 keys.

