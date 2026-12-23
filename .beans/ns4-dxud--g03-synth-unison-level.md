---
# ns4-dxud
title: 'Synth audit G03: Unison level 3 to 6 dB low on the VA and WAVE paths'
status: todo
type: task
priority: low
created_at: 2026-11-28T20:30:00Z
updated_at: 2026-12-23T00:00:00Z
parent: ns4-lle1
---

## Context
Gap G03 of the fast synth engine audit ([synth-fast-engine-audit](../docs/research/synth-fast-engine-audit.md), bean `ns4-3hga`): Unison level 3 to 6 dB low on the VA and WAVE paths. Rank 19 of 34: 36 factory programs, 45 sounding layers, audibility 4 of 5, score 144.

Now: Level `1 / sqrt(N)` (`render.rs:118-131`, EMPIRICAL); the firmware weights `0.92388 / 0.38268` are VERIFIED words (`--synth-unison-weights`, D178) and stay off until the SHAPE / MULTI / SUPER rows are refit (D194).

Why this audibility: Native unison is 3 to 6 dB low per channel on the VA and WAVE paths (36 programs).

## Higher Goal
Make the fast synth engine sound like the firmware on the factory programs that use this parameter, with the LLE (ARM0 + SHARC) as the reference once SY1SY2 and SMP are driven offline (epic `ns4-lle1`).

## Acceptance Criteria
- [ ] Spec or firmware fact found and recorded in `docs/research/` with Checked, Sources, Question, Implications, Follow-ups: Phase-averaged oracle level for the unison lane mix.
- [x] LLE trace taken (or recorded as not needed): ORG trace with the weights words on a PURE saw.
- [ ] Hardware recording compared (or recorded as not available): Unison 0..3 level on a saw, one note.
- [ ] Engine change with a unit test that fails without it and provenance tags (VERIFIED / EMPIRICAL / ASSUMED) on every new constant: Flip `synth_unison_weights` after the row refit.
- [ ] `docs/specs/synth-engine.md` and the audit table updated in the same commit; `python tools/check_tests.py` and the checks of `AGENTS.md` pass

## Out of Scope
Any other gap of the audit; flipping a default without owner approval and a hardware or oracle comparison; committing firmware bytes, bank data or recordings (D20, D128).

## Summary of Changes
None yet: audit entry only. Related: `docs/research/synth-unison-level.md`.

2026-12-23: #1151 (D1151) made the opt-in `--synth-unison-weights` sum as loud as one voice, analog and wavetable only. The default is unchanged.
