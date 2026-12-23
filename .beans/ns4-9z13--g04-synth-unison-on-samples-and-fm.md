---
# ns4-9z13
title: 'Synth audit G04: Unison ignored on SAMPLES and FM layers'
status: todo
type: task
priority: low
created_at: 2026-11-28T20:30:00Z
updated_at: 2026-12-23T00:00:00Z
parent: ns4-lle1
---

## Context
Gap G04 of the fast synth engine audit ([synth-fast-engine-audit](../docs/research/synth-fast-engine-audit.md), bean `ns4-3hga`): Unison ignored on SAMPLES and FM layers. Rank 20 of 34: 33 factory programs, 46 sounding layers, audibility 4 of 5, score 132.

Now: `render.rs:453-496`; the doc says 'unmodelled'; the firmware has a detune set for samples that is not captured.

Why this audibility: Unison on a SAMPLES or FM layer (46 layers) is silently dropped.

## Higher Goal
Make the fast synth engine sound like the firmware on the factory programs that use this parameter, with the LLE (ARM0 + SHARC) as the reference once SY1SY2 and SMP are driven offline (epic `ns4-lle1`).

## Acceptance Criteria
- [ ] Spec or firmware fact found and recorded in `docs/research/` with Checked, Sources, Question, Implications, Follow-ups: What `kOscUnison` does for SAMPLES and FM voices in the SY image.
- [ ] LLE trace taken (or recorded as not needed): SY trace with Unison 1..3 on a SAMPLES and on an FM layer.
- [ ] Hardware recording compared (or recorded as not available): Unison 3 on a strings sample.
- [ ] Engine change with a unit test that fails without it and provenance tags (VERIFIED / EMPIRICAL / ASSUMED) on every new constant: Render the detuned partner voices for those modes per the trace.
- [ ] `docs/specs/synth-engine.md` and the audit table updated in the same commit; `python tools/check_tests.py` and the checks of `AGENTS.md` pass

## Out of Scope
Any other gap of the audit; flipping a default without owner approval and a hardware or oracle comparison; committing firmware bytes, bank data or recordings (D20, D128).

## Summary of Changes
None yet: audit entry only. Related: `docs/research/synth-unison-level.md`.

(2026-12-23: sample layers and FM in progress in a parallel session; text not re-audited.)
