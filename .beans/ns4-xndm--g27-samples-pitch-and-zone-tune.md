---
# ns4-xndm
title: 'Synth audit G27: SAMPLES pitch: 12-TET from the zone root, firmware zone key and tune unknown'
status: todo
type: task
priority: normal
created_at: 2026-11-28T20:30:00Z
updated_at: 2026-12-23T00:00:00Z
parent: ns4-lle1
---

## Context
Gap G27 of the fast synth engine audit ([synth-fast-engine-audit](../docs/research/synth-fast-engine-audit.md), bean `ns4-3hga`): SAMPLES pitch: 12-TET from the zone root, firmware zone key and tune unknown. Rank 11 of 34: 119 factory programs, 215 sounding layers, audibility 2 of 5, score 238.

Now: `voice_alloc.rs:100-115` (ASSUMED, `tests_sample_pitch.rs:26`); `--sample-pitch fw` (VERIFIED law, ASSUMED entry `e`) is off; the kernel key ignores Octave Shift.

Why this audibility: The pitch law is plain 12-TET from the zone root; the ARM feeds a per-zone key and tune (about +3.7 semitones on the first zones) that the engine does not model, but no recording shows an audible detune.

## Higher Goal
Make the fast synth engine sound like the firmware on the factory programs that use this parameter, with the LLE (ARM0 + SHARC) as the reference once SY1SY2 and SMP are driven offline (epic `ns4-lle1`).

## Acceptance Criteria
- [x] Spec or firmware fact found and recorded in `docs/research/` with Checked, Sources, Question, Implications, Follow-ups: Source of `[zone + 0x60]` and `[zone + 0x10]` in the sample map; writer of the pitch entry `e` (OQ22, eight hunts without result).
- [ ] LLE trace taken (or recorded as not needed): SMP / SY trace of the per-voice step word for 5 keys of one multisample.
- [ ] Hardware recording compared (or recorded as not available): A sustained sample at A4 against a tuner.
- [ ] Engine change with a unit test that fails without it and provenance tags (VERIFIED / EMPIRICAL / ASSUMED) on every new constant: Take the step from the traced word (`sinc/step_join.rs`), make the kernel key include Octave Shift.
- [ ] `docs/specs/synth-engine.md` and the audit table updated in the same commit; `python tools/check_tests.py` and the checks of `AGENTS.md` pass

## Out of Scope
Any other gap of the audit; flipping a default without owner approval and a hardware or oracle comparison; committing firmware bytes, bank data or recordings (D20, D128).

## Summary of Changes
None yet: audit entry only. Related: `ns4-hdqg`, `docs/research/sy-pitch-writer-static-census.md`.

(2026-12-23: sample layers in progress in a parallel session; text not re-audited.)
