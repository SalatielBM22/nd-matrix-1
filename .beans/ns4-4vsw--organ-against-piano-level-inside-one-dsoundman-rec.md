---
# ns4-4vsw
title: Organ against piano level inside one DSoundman recording (K, OQ24)
status: completed
type: task
created_at: 2026-12-22T14:46:21Z
updated_at: 2026-12-22T14:46:21Z
parent: ns4-4qrk
---

**Context**: `K = 2.8` is EMPIRICAL (OQ24). Organ and piano levels had only been compared across different clips. PR 1136 added a note truth set.

**Higher Goal**: an organ against piano level that rests on hardware evidence.

**Acceptance Criteria**
- [x] A recording with organ and piano programs is rendered natively with the identified presets and the same notes
- [x] Measured ratio, uncertainty and confounders written up
- [x] LLE checked where it can render (organ only)
- [x] Opt-in scale, or a statement that the videos cannot settle it (statement: they cannot; no scale)

**Out of Scope**: default changes; a hardware capture.

## Summary of Changes

`docs/research/organ-piano-video-level.md`, three data JSON files, `tools/organ_piano_video_level.py` and `organ_piano_video_metrics.py` with tests, OQ24, audio-remaining row 3. Native default organ against piano is -2.5 / +0.9 dB from the video (range -4 to +6.5), so no default or opt-in change.
