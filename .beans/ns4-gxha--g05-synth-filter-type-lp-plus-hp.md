---
# ns4-gxha
title: 'Synth audit G05: Filter type LP+HP (raw 3) plays as LP12'
status: todo
type: task
priority: normal
created_at: 2026-11-28T20:30:00Z
updated_at: 2026-11-28T20:30:00Z
parent: ns4-lle1
---

## Context
Gap G05 of the fast synth engine audit ([synth-fast-engine-audit](../docs/research/synth-fast-engine-audit.md), bean `ns4-3hga`): Filter type LP+HP (raw 3) plays as LP12. Rank 13 of 34: 40 factory programs, 52 sounding layers, audibility 5 of 5, score 200.

Now: Raw type 3 decodes as LP12 (`cbin/synth_raw.rs:43-47`, ASSUMED); the exact stage `fw_stage3.rs` is VERIFIED against the oracle but off (`--synth-stage3`, `tests_fw_stage3_golden.rs`). 52 sounding layers use it with the filter on.

Why this audibility: A different filter kind (the firmware stage is a peak / notch, not a 12 dB low pass) on 40 programs; the type is the front-panel LP+HP position.

## Higher Goal
Make the fast synth engine sound like the firmware on the factory programs that use this parameter, with the LLE (ARM0 + SHARC) as the reference once SY1SY2 and SMP are driven offline (epic `ns4-lle1`).

## Acceptance Criteria
- [ ] Spec or firmware fact found and recorded in `docs/research/` with Checked, Sources, Question, Implications, Follow-ups: How cutoff and resonance map to the stage parameters, and the level of the type ([synth-filter-t3](../docs/research/synth-filter-t3.md)).
- [ ] LLE trace taken (or recorded as not needed): SY filter trace for type 3 at 3 cutoff and 3 resonance values.
- [ ] Hardware recording compared (or recorded as not available): LP+HP program (for example the factory programs that use it) against the emulator with `--synth-stage3`.
- [ ] Engine change with a unit test that fails without it and provenance tags (VERIFIED / EMPIRICAL / ASSUMED) on every new constant: Make the stage the default for type 3 after the level and parameter map are fixed.
- [ ] `docs/specs/synth-engine.md` and the audit table updated in the same commit; `python tools/check_tests.py` and the checks of `AGENTS.md` pass

## Out of Scope
Any other gap of the audit; flipping a default without owner approval and a hardware or oracle comparison; committing firmware bytes, bank data or recordings (D20, D128).

## Summary of Changes
None yet: audit entry only. Related: `docs/research/synth-filter-t3.md`, `ns4-jfym`.
