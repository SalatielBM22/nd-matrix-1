---
# ns4-qtoo
title: 'Synth audit G14: Osc Ctrl to stage shape word only checked at the idle word'
status: todo
type: task
priority: normal
created_at: 2026-11-28T20:30:00Z
updated_at: 2026-12-23T00:00:00Z
parent: ns4-lle1
---

## Context
Gap G14 of the fast synth engine audit ([synth-fast-engine-audit](../docs/research/synth-fast-engine-audit.md), bean `ns4-3hga`): Osc Ctrl to stage shape word only checked at the idle word. Rank 9 of 34: 128 factory programs, 183 sounding layers, audibility 2 of 5, score 256.

Now: `shape word = Osc Ctrl` is EMPIRICAL on two SHAPE programs; SHAPE SINE, SHAPE 3 / 4, SYNC, SUB use it unverified (`fw_stages/mod.rs:140-190`); 9 waves ignore Osc Ctrl.

Why this audibility: Osc Ctrl is non-zero on 183 ANALOG layers; the stage cores are exact but the knob to shape-word link is only verified at the idle word, so the timbre can be wrong at any non-zero knob.

## Higher Goal
Make the fast synth engine sound like the firmware on the factory programs that use this parameter, with the LLE (ARM0 + SHARC) as the reference once SY1SY2 and SMP are driven offline (epic `ns4-lle1`).

## Acceptance Criteria
- [ ] Spec or firmware fact found and recorded in `docs/research/` with Checked, Sources, Question, Implications, Follow-ups: The ARM writer of the P-block shape words and its dependence on `kOscCtrl` per stage (OQ22).
- [ ] LLE trace taken (or recorded as not needed): ORG trace with `kOscCtrl` swept 0..127 per stage family.
- [ ] Hardware recording compared (or recorded as not available): Osc Ctrl sweep on SHAPE SINE 0 and SYNC 2, recorded.
- [ ] Engine change with a unit test that fails without it and provenance tags (VERIFIED / EMPIRICAL / ASSUMED) on every new constant: Replace `shape = ctrl` by the captured word law per stage.
- [ ] `docs/specs/synth-engine.md` and the audit table updated in the same commit; `python tools/check_tests.py` and the checks of `AGENTS.md` pass

## Out of Scope
Any other gap of the audit; flipping a default without owner approval and a hardware or oracle comparison; committing firmware bytes, bank data or recordings (D20, D128).

## Summary of Changes
None yet: audit entry only. Related: `docs/research/synth-p-writer.md`, `docs/research/synth-p-fit.md`.

2026-12-23: the ARM word for `kOscCtrl` is `-0.5 + knob / 127` (VERIFIED, [synth-knob-words](../docs/research/synth-knob-words.md)). The link from that word to the stage shape word is still ASSUMED (`synth/p_stage_words.rs`). #1113 (opt-in `--synth-fixed-osc-ctrl`, [synth-osc-ctrl-fixed](../docs/research/synth-osc-ctrl-fixed.md)) makes WAVE and PURE pulse ignore Osc Ctrl.
