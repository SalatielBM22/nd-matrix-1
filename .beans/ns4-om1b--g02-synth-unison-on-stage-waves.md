---
# ns4-om1b
title: 'Synth audit G02: Unison knob ignored on firmware-stage ANALOG waves'
status: todo
type: task
priority: normal
created_at: 2026-11-28T20:30:00Z
updated_at: 2026-11-28T20:30:00Z
parent: ns4-lle1
---

## Context
Gap G02 of the fast synth engine audit ([synth-fast-engine-audit](../docs/research/synth-fast-engine-audit.md), bean `ns4-3hga`): Unison knob ignored on firmware-stage ANALOG waves. Rank 7 of 34: 95 factory programs, 127 sounding layers, audibility 4 of 5, score 380.

Now: The stage branch (`render.rs:361`) runs before the unison branch (`render.rs:366`); stage waves play their fixed P-word unison. The kOscUnison to stage-word mapping is not captured ([synth-unison-level](../docs/research/synth-unison-level.md) follow-up 2, OQ22).

Why this audibility: The Unison knob is the main fattening control of leads and pads; on SUPER, MULTI, SHAPE and SYNC waves it does nothing (127 layers).

## Higher Goal
Make the fast synth engine sound like the firmware on the factory programs that use this parameter, with the LLE (ARM0 + SHARC) as the reference once SY1SY2 and SMP are driven offline (epic `ns4-lle1`).

## Acceptance Criteria
- [ ] Spec or firmware fact found and recorded in `docs/research/` with Checked, Sources, Question, Implications, Follow-ups: How the ARM turns `kOscUnison` into the stage P-block words (voice ratios and weights `a`, `b`) for each stage family.
- [ ] LLE trace taken (or recorded as not needed): ORG core 2 stage run with `kOscUnison` 0..3 on SUPER 0, MULTI 1, SHAPE 0: the P-block words per voice.
- [ ] Hardware recording compared (or recorded as not available): Unison 0 / 1 / 2 / 3 on Super Saw and on a SHAPE wave, level and spectrum.
- [ ] Engine change with a unit test that fails without it and provenance tags (VERIFIED / EMPIRICAL / ASSUMED) on every new constant: Feed the stage with the captured unison words; keep the VA path as is.
- [ ] `docs/specs/synth-engine.md` and the audit table updated in the same commit; `python tools/check_tests.py` and the checks of `AGENTS.md` pass

## Out of Scope
Any other gap of the audit; flipping a default without owner approval and a hardware or oracle comparison; committing firmware bytes, bank data or recordings (D20, D128).

## Summary of Changes
None yet: audit entry only. Related: `ns4-jc3j`, `docs/research/synth-unison-level.md`.
