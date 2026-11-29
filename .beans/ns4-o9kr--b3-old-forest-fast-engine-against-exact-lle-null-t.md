---
# ns4-o9kr
title: 'B3 Old Forest: fast engine against exact LLE null test'
status: todo
type: task
created_at: 2026-11-29T06:04:02Z
updated_at: 2026-11-29T06:04:02Z
parent: ns4-lle1
blocked_by:
    - ns4-gqyu
---

## Context

The organ path already renders audibly through the exact LLE with `--boot-log --volume` (`B3 Old Forest`: 7,230 non-zero frames, 0.099016 / 0.014963, [lle4-live-audio](docs/research/lle4-live-audio.md)), independent of the piano library. No fast-versus-exact comparison exists for it ([a52-end-to-end](docs/research/a52-end-to-end.md) Follow-up 3).

## Higher Goal

The first real fast-versus-exact error numbers, without waiting for the piano break.

## Acceptance Criteria

- [ ] Same MIDI rendered by `ns4 render-patch` and `lle_engine_run`, resampled to one rate
- [ ] `wav_stats` / `audio_compare` numbers recorded in a research note
- [ ] Differences named and tagged

## Out of Scope

- Piano programs.

## Summary of Changes

(fill in when done)
