---
# ns4-zasz
title: 'Synth audit G09: Amp envelope has no 0.5 stop level: finite Decay falls to silence'
status: todo
type: task
priority: normal
created_at: 2026-11-28T20:30:00Z
updated_at: 2026-12-23T00:00:00Z
parent: ns4-lle1
---

## Context
Gap G09 of the fast synth engine audit ([synth-fast-engine-audit](../docs/research/synth-fast-engine-audit.md), bean `ns4-3hga`): Amp envelope has no 0.5 stop level: finite Decay falls to silence. Rank 14 of 34: 66 factory programs, 102 sounding layers, audibility 3 of 5, score 198.

Now: `sustain_level` is 0 or 1 (`synth_params.rs:120`); the oracle record chain stops at 0.5 (VERIFIED chain, audibility ASSUMED, [synth-env-law](../docs/research/synth-env-law.md) s3); opt-in `--synth-fw-adr-law`.

Why this audibility: 102 layers have a finite Decay; whether the note stops at 0.5 or at silence is heard on every held note of those programs, but the hardware behaviour is not confirmed.

## Higher Goal
Make the fast synth engine sound like the firmware on the factory programs that use this parameter, with the LLE (ARM0 + SHARC) as the reference once SY1SY2 and SMP are driven offline (epic `ns4-lle1`).

## Acceptance Criteria
- [ ] Spec or firmware fact found and recorded in `docs/research/` with Checked, Sources, Question, Implications, Follow-ups: Whether the output stage maps the 0.5 stop to full silence.
- [ ] LLE trace taken (or recorded as not needed): SY amp-gain word over a 10 s held note with finite Decay.
- [ ] Hardware recording compared (or recorded as not available): Hold a note 10 s on an ADR patch with Decay 3 s, measure the level at 6 s.
- [ ] Engine change with a unit test that fails without it and provenance tags (VERIFIED / EMPIRICAL / ASSUMED) on every new constant: Adopt the settled law with G08 and G10.
- [ ] `docs/specs/synth-engine.md` and the audit table updated in the same commit; `python tools/check_tests.py` and the checks of `AGENTS.md` pass

## Out of Scope
Any other gap of the audit; flipping a default without owner approval and a hardware or oracle comparison; committing firmware bytes, bank data or recordings (D20, D128).

## Summary of Changes
None yet: audit entry only. Related: `ns4-ael4`, `ns4-lvl1`.

## Notes (2026-12-22)

[synth-adr-sustain-consumer](../docs/research/synth-adr-sustain-consumer.md): `--synth-fw-adr-law` used the 0.5 chain floor as amp gain (factory jumps up to 14 dB). It now applies the floor to the filter only. No local oracle observes the amp gain: the LLE synth tap is before the amp envelope and the voice to bus stage is not installed (OQ70). The criteria above stay open.

(2026-12-23: synth envelope in progress in a parallel session; text not re-audited.)
