---
# ns4-o000
title: 'Synth audit G10: Filter envelope depth: 8 octaves model against the 127 semitone firmware law'
status: todo
type: task
priority: high
created_at: 2026-11-28T20:30:00Z
updated_at: 2026-12-23T00:00:00Z
parent: ns4-lle1
---

## Context
Gap G10 of the fast synth engine audit ([synth-fast-engine-audit](../docs/research/synth-fast-engine-audit.md), bean `ns4-3hga`): Filter envelope depth: 8 octaves model against the 127 semitone firmware law. Rank 5 of 34: 190 factory programs, 345 sounding layers, audibility 3 of 5, score 570.

Now: Default: `2^(amount x 8 x level)` octaves (`render.rs:531-537`, EMPIRICAL, one clip +/-1 octave). Firmware: 127 semitones (10.58 octaves) in the cutoff index sum, VERIFIED at the oracle, opt-in `--synth-fw-env-law` because the clips score worse ([default-flip-audit](../docs/research/default-flip-audit.md) s1, [synth-0x2f-filter-env-adr](../docs/research/synth-0x2f-filter-env-adr.md)).

Why this audibility: The filter envelope sweeps most factory sounds (345 layers with a non-zero amount); a depth error changes the tone of the attack on a whole class of programs.

## Higher Goal
Make the fast synth engine sound like the firmware on the factory programs that use this parameter, with the LLE (ARM0 + SHARC) as the reference once SY1SY2 and SMP are driven offline (epic `ns4-lle1`).

## Acceptance Criteria
- [ ] Spec or firmware fact found and recorded in `docs/research/` with Checked, Sources, Question, Implications, Follow-ups: Which part of the envelope to cutoff chain (sustain 0.5, rates, knob law, display-to-word map) makes the verified law sound wrong.
- [ ] LLE trace taken (or recorded as not needed): SY trace of the cutoff word of a sounding voice through a full envelope at Env Amt 2, 5, 10.
- [ ] Hardware recording compared (or recorded as not available): Filter sweep of a saw at three Env Amt values with fixed decay, spectrogram.
- [ ] Engine change with a unit test that fails without it and provenance tags (VERIFIED / EMPIRICAL / ASSUMED) on every new constant: Make the firmware law the default together with G08 and G09 after the clips improve.
- [ ] `docs/specs/synth-engine.md` and the audit table updated in the same commit; `python tools/check_tests.py` and the checks of `AGENTS.md` pass

## Out of Scope
Any other gap of the audit; flipping a default without owner approval and a hardware or oracle comparison; committing firmware bytes, bank data or recordings (D20, D128).

## Summary of Changes
None yet: audit entry only. Related: `ns4-lvl1`, `ns4-ael4`.

(2026-12-23: synth envelope in progress in a parallel session; text not re-audited.)
