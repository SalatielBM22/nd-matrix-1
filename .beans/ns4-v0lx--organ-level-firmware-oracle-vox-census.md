---
# ns4-v0lx
title: 'Organ level against the firmware oracle: Vox lane exact, census at a settled swell'
status: in-progress
type: task
priority: normal
created_at: 2026-12-21T02:00:00Z
updated_at: 2026-12-21T16:00:00Z
---

## Context
Vox level word and the LLE host 10.4 dB under the Vox clip (OQ24, audio-remaining rows 3, 9, 25). Items 2 to 4 of the brief (Pipe weight scale, Farfisa state, percussion consumer) stay open.

## Higher Goal
Native core matches the firmware; the LLE is the oracle.

## Acceptance Criteria
- [x] Native chain compared with the LLE lane on Vox programs at a settled swell, commands recorded
- [x] Census tool fixed (run length, stale WAV, plain run), tests added
- [ ] Pipe weight scale, Farfisa state, percussion consumer (follow-ups of the note)

## Out of Scope
Default audio changes; hardware clips.

## Summary of Changes
`docs/research/organ-level-firmware-oracle.md` (+ data json), D374, `tools/organ_level_census.py` (+ tests), ROADMAP line.
