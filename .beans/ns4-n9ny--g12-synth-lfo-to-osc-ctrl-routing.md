---
# ns4-n9ny
title: 'Synth audit G12: LFO to Osc Ctrl does not reach stage, SHAPE, SUPER or SAMPLES oscillators'
status: todo
type: task
priority: low
created_at: 2026-11-28T20:30:00Z
updated_at: 2026-11-28T20:30:00Z
parent: ns4-lle1
---

## Context
Gap G12 of the fast synth engine audit ([synth-fast-engine-audit](../docs/research/synth-fast-engine-audit.md), bean `ns4-3hga`): LFO to Osc Ctrl does not reach stage, SHAPE, SUPER or SAMPLES oscillators. Rank 17 of 34: 44 factory programs, 55 sounding layers, audibility 4 of 5, score 176.

Now: Reaches WAVE (+/-0.5), FM (+/-0.4) and PURE pulses only (`render.rs:80-86,459`, `render_va.rs:67-70`); stage oscillators never read it.

Why this audibility: LFO to Osc Ctrl is a common sweep on SHAPE and SUPER leads (55 layers) and has no effect there.

## Higher Goal
Make the fast synth engine sound like the firmware on the factory programs that use this parameter, with the LLE (ARM0 + SHARC) as the reference once SY1SY2 and SMP are driven offline (epic `ns4-lle1`).

## Acceptance Criteria
- [ ] Spec or firmware fact found and recorded in `docs/research/` with Checked, Sources, Question, Implications, Follow-ups: Which strip word the LFO adds to for Osc Ctrl and whether it enters the stage shape word.
- [ ] LLE trace taken (or recorded as not needed): ORG stage trace with LFO to Osc Ctrl at depth 5.
- [ ] Hardware recording compared (or recorded as not available): LFO on SHAPE SINE 0, 1 Hz, depth 5.
- [ ] Engine change with a unit test that fails without it and provenance tags (VERIFIED / EMPIRICAL / ASSUMED) on every new constant: Modulate the stage control with the LFO per the traced sum.
- [ ] `docs/specs/synth-engine.md` and the audit table updated in the same commit; `python tools/check_tests.py` and the checks of `AGENTS.md` pass

## Out of Scope
Any other gap of the audit; flipping a default without owner approval and a hardware or oracle comparison; committing firmware bytes, bank data or recordings (D20, D128).

## Summary of Changes
None yet: audit entry only. Related: `docs/research/dsoundman-synth-lfo.md`.
