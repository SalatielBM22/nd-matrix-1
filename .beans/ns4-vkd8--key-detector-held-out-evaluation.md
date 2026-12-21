---
# ns4-vkd8
title: Key detector held-out evaluation
status: completed
type: task
created_at: 2026-12-21T18:00:00Z
updated_at: 2026-12-21T18:00:00Z
parent: ns4-trkb
---

## Context
The video key-state numbers of D378 are in-sample (58 notes, 3 windows, 2 videos).

## Higher Goal
Know which detector changes hold on data they were not chosen on.

## Acceptance Criteria
- [x] Leave-one-window-out evaluation with Wilson 95% intervals, extra truth files accepted
- [x] Confidence-weighted audio x video rules compared held out, all opt-in
- [x] Per-boundary gap line fit with a synthetic test
- [ ] Gap line fit measured on real frames (needs the local clips)

## Out of Scope
Editing `key_truth.json`; default changes in `video_ref.py`; new project dependencies.

## Summary of Changes
`tools/key_lowo.py`, `key_rules.py`, `key_gaplines.py`, `data/key_lowo_results.json`, research s7 and s8, D430 to D432. No variant beat the shipped rule held out. The one unticked box is left for a session that has the clips.
