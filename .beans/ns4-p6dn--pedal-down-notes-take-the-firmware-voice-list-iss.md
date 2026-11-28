---
# ns4-p6dn
title: 'Pedal-down notes take the firmware voice list by default (issue #679)'
status: completed
type: task
created_at: 2026-11-28T14:00:00Z
updated_at: 2026-11-28T18:30:00Z
---

## Context
Issue #679: notes played while the sustain pedal is held are quieter. The legacy damper-stroke path starts one voice where the firmware starts two (extra voice + main), 3.7 to 6.8 dB quieter on real grands and uprights (D262, PR #699).

## Higher Goal
Match the firmware voice list in every pedal state; the pedal only changes when voices are released.

## Acceptance Criteria
- [x] Deterministic repro test (`piano/pedal_voices.rs`): -6.02 / -6.02 / -6.54 dB before, 0.00 dB after
- [x] `firmware_pedal_voices` defaults to true; `--legacy-piano-pedal-voices` and `--legacy-all` opt out; GUI Piano preset copies the flag
- [x] Real-sound check reproducible: `piano_pedal_level`, ARM run `tools/arm_piano_pedal.py`, census `piano_voice_census`
- [x] D262, spec, research notes, audit and ROADMAP updated; D262 status `accepted` (owner approval 2026-11-28)
- [x] Owner approves D262 (flip Status and Decided by), PR #699 merged
- [ ] Key-up record placement under the pedal (OQ20) modelled or closed with evidence (separate session)

## Out of Scope
Key-up record placement (OQ20), slew, chain scale, the Velvet clip spectral gap.

## Summary of Changes
See PR #699.
