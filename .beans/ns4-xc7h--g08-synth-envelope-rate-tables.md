---
# ns4-xc7h
title: 'Synth audit G08: Envelope rate tables are the stale sweep (up to 2.5x off)'
status: todo
type: task
priority: high
created_at: 2026-11-28T20:30:00Z
updated_at: 2026-12-23T00:00:00Z
parent: ns4-lle1
---

## Context
Gap G08 of the fast synth engine audit ([synth-fast-engine-audit](../docs/research/synth-fast-engine-audit.md), bean `ns4-3hga`): Envelope rate tables are the stale sweep (up to 2.5x off). Rank 4 of 34: 289 factory programs, 581 sounding layers, audibility 2 of 5, score 578.

Now: Knob index and record stepping are VERIFIED, the default tables are the stale sweep (`synth/fw_env_rates.rs:122`; 104 of 129 indexes off by more than 2 %). The settled tables are VERIFIED (D237, `synth-env-pass-period.md`) and opt-in (`--synth-settled-rates`).

Why this audibility: Attack, decay and release times are off by up to 2.5x at some knob values; heard as timing, but the settled tables alone made 7 to 8 of 17 clips worse, so the true error is not isolated.

## Higher Goal
Make the fast synth engine sound like the firmware on the factory programs that use this parameter, with the LLE (ARM0 + SHARC) as the reference once SY1SY2 and SMP are driven offline (epic `ns4-lle1`).

## Acceptance Criteria
- [x] Spec or firmware fact found and recorded in `docs/research/` with Checked, Sources, Question, Implications, Follow-ups: Why the settled tables score worse: the envelope to cutoff path (G10) and the level link (`ns4-lvl1`) hide the error.
- [ ] LLE trace taken (or recorded as not needed): None beyond what exists; a SY trace of the envelope record under velocity would close the level link.
- [ ] Hardware recording compared (or recorded as not available): Attack and release times of an amp-only patch at 4 knob values, to separate the table from the cutoff path.
- [ ] Engine change with a unit test that fails without it and provenance tags (VERIFIED / EMPIRICAL / ASSUMED) on every new constant: Flip `synth_settled_rates` after G10 is fixed.
- [ ] `docs/specs/synth-engine.md` and the audit table updated in the same commit; `python tools/check_tests.py` and the checks of `AGENTS.md` pass

## Out of Scope
Any other gap of the audit; flipping a default without owner approval and a hardware or oracle comparison; committing firmware bytes, bank data or recordings (D20, D128).

## Summary of Changes
None yet: audit entry only. Related: `ns4-pp35`, `ns4-lvl1`, `docs/research/synth-env-pass-period.md`, `default-flip-audit.md`.

(2026-12-23: synth envelope in progress in a parallel session; text not re-audited.)
