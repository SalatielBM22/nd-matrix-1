---
# ns4-96r4
title: 'Synth audit G30: Filter Drive is decoded but plays nothing on the strip chain'
status: todo
type: task
priority: normal
created_at: 2026-11-28T20:30:00Z
updated_at: 2026-11-28T20:30:00Z
parent: ns4-lle1
---

## Context
Gap G30 of the fast synth engine audit ([synth-fast-engine-audit](../docs/research/synth-fast-engine-audit.md), bean `ns4-3hga`): Filter Drive is decoded but plays nothing on the strip chain. Rank 10 of 34: 80 factory programs, 110 sounding layers, audibility 3 of 5, score 240.

Now: `filter_drive` is decoded (`cbin/synth_preset.rs:418`) and only used by the legacy ZDF branch (`render.rs:605,640`); the strip chain ignores it. The drive byte does not move the stage record ([synth-env-oracle-trace](../docs/research/synth-env-oracle-trace.md)); its DSP effect was never traced.

Why this audibility: 110 layers set Drive 1 to 3; whatever Drive does in the firmware (level, saturation) is absent.

## Higher Goal
Make the fast synth engine sound like the firmware on the factory programs that use this parameter, with the LLE (ARM0 + SHARC) as the reference once SY1SY2 and SMP are driven offline (epic `ns4-lle1`).

## Acceptance Criteria
- [ ] Spec or firmware fact found and recorded in `docs/research/` with Checked, Sources, Question, Implications, Follow-ups: Where `kFltDrive` lands (strip word, filter stage input gain or a separate saturator).
- [ ] LLE trace taken (or recorded as not needed): SY filter stage run with drive 0..3 at fixed input.
- [ ] Hardware recording compared (or recorded as not available): Saw through a closed LP24 at Drive 0 and 3: level and harmonics.
- [ ] Engine change with a unit test that fails without it and provenance tags (VERIFIED / EMPIRICAL / ASSUMED) on every new constant: Add the drive stage per the trace; test against the recorded words.
- [ ] `docs/specs/synth-engine.md` and the audit table updated in the same commit; `python tools/check_tests.py` and the checks of `AGENTS.md` pass

## Out of Scope
Any other gap of the audit; flipping a default without owner approval and a hardware or oracle comparison; committing firmware bytes, bank data or recordings (D20, D128).

## Summary of Changes
None yet: audit entry only. Related: `ns4-wdo6`.
