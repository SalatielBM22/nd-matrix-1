---
# ns4-dowg
title: 'Synth audit G07: Cutoff unit, per-wave row and per-type factors are fitted, not firmware'
status: todo
type: task
priority: high
created_at: 2026-11-28T20:30:00Z
updated_at: 2026-12-23T00:00:00Z
parent: ns4-lle1
---

## Context
Gap G07 of the fast synth engine audit ([synth-fast-engine-audit](../docs/research/synth-fast-engine-audit.md), bean `ns4-3hga`): Cutoff unit, per-wave row and per-type factors are fitted, not firmware. Rank 2 of 34: 233 factory programs, 444 sounding layers, audibility 3 of 5, score 699.

Now: Default cutoff = display Hz x per-wave P row x per-type factor (LP12 1.4, LP24 1.0, LP M 0.8, BP 1.4, HP 1.0; SUPER + LP24 x 4.4), all EMPIRICAL on 1 to 5 clips each (`synth/p_type.rs:18-43`, `p_table.rs:260-304`). The oracle voice law has no per-type factor and an open stage-rate unit (F against 2F) ([synth-cutoff-voice-law](../docs/research/synth-cutoff-voice-law.md), [synth-filter-type-corners](../docs/research/synth-filter-type-corners.md)).

Why this audibility: A brightness error of the whole filter section on 233 programs; the size per program is unknown (fits agree to a few dB on 15 clips), hence 3.

## Higher Goal
Make the fast synth engine sound like the firmware on the factory programs that use this parameter, with the LLE (ARM0 + SHARC) as the reference once SY1SY2 and SMP are driven offline (epic `ns4-lle1`).

## Acceptance Criteria
- [ ] Spec or firmware fact found and recorded in `docs/research/` with Checked, Sources, Question, Implications, Follow-ups: The stage-rate unit (`UNIT_2F` is ASSUMED, `fw_filter_law.rs:43`) and whether the per-type factors are an artefact of the envelope-to-cutoff path (the settled tables alone score worse, [synth-validation](../docs/research/synth-validation.md) s7).
- [ ] LLE trace taken (or recorded as not needed): SY filter chain trace of a sounding voice per filter type at fixed knob values (corner and gain per type), once SY1SY2 is driven.
- [ ] Hardware recording compared (or recorded as not available): White noise (or a flat sample) through each filter type at 3 cutoff knobs: corner frequency and slope ([synth-hardware-sweep-plan](../docs/research/synth-hardware-sweep-plan.md)).
- [ ] Engine change with a unit test that fails without it and provenance tags (VERIFIED / EMPIRICAL / ASSUMED) on every new constant: Replace the fitted factors by the firmware law behind `--synth-fw-filter`, then flip the default after the hold-out clips.
- [ ] `docs/specs/synth-engine.md` and the audit table updated in the same commit; `python tools/check_tests.py` and the checks of `AGENTS.md` pass

## Out of Scope
Any other gap of the audit; flipping a default without owner approval and a hardware or oracle comparison; committing firmware bytes, bank data or recordings (D20, D128).

## Summary of Changes
None yet: audit entry only. Related: `ns4-jfym`, `docs/research/synth-filter-type-corners.md`.

2026-12-23: the stage-rate unit in the first criterion is settled (`UNIT_2F_BASE = 1.0` VERIFIED, D276, `synth/fw_filter_law.rs`; `UNIT_2F` stays EMPIRICAL). The exact Ladder24 pole is the default (D363). The firmware cutoff knob word is opt-in `--synth-knob-words` (D490, #1077). Remaining: the per-type and per-wave factors are still EMPIRICAL (`synth/p_type.rs`, `p_table.rs`).
