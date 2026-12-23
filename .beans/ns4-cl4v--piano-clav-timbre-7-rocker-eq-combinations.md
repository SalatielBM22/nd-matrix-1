---
# ns4-cl4v
title: 'Piano: Clav TIMBRE (7 pickup EQ combinations) in the engine'
status: todo
type: task
priority: normal
created_at: 2026-12-21T00:00:00Z
updated_at: 2026-12-23T00:00:00Z
---

## Context
Manual p.26: Clav TIMBRE is the 7 combinations of the Soft, Treble and Brilliant rockers. The engine has no Clav timbre: `PianoTimbre` (`piano.rs`) is Off/Soft/Mid/Bright/Dyno1/Dyno2 and `piano/timbre_gain.rs::raw_of` collapses the Clav masks 6 and 7 to Bright. The GUI stores the rocker bits as UI only. See [manual-v16x-crosscheck](../docs/research/manual-v16x-crosscheck.md) D1, OQ74.

## Higher Goal
Clav and Harpsichord programs with a stored Timbre sound like the instrument.

## Acceptance Criteria
- [ ] Decide the source of the curves (firmware Clav class modes below `0x10`, or measured) and record it in OQ74
- [ ] Engine type for the 7 combinations, mapped to the stored `kEq` value, default (no Timbre) bit-identical
- [ ] Tests: each combination changes the spectrum as named, default render unchanged
- [ ] Constants tagged VERIFIED / EMPIRICAL / ASSUMED; `docs/specs/piano-engine.md` s4 updated

## Out of Scope
Acoustic and Electric Timbre curves.

2026-12-23: #1119 traced the eight Clav modes ([piano-timbre-gain](../docs/research/piano-timbre-gain.md) s2.1): they change no note-on word and can only act through request `0xC00B29E8` or the sound chips. That consumer is open (OQ74).
