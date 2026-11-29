---
# ns4-5m4r
title: 'Synth audit G01: SAMPLES velocity layers ignored (first zone covering the key always plays)'
status: in-progress
type: task
priority: high
created_at: 2026-11-28T20:30:00Z
updated_at: 2026-11-28T20:30:00Z
parent: ns4-lle1
---

## Context
Gap G01 of the fast synth engine audit ([synth-fast-engine-audit](../docs/research/synth-fast-engine-audit.md), bean `ns4-3hga`): SAMPLES velocity layers ignored (first zone covering the key always plays). Rank 3 of 34: 119 factory programs, 215 sounding layers, audibility 5 of 5, score 595.

Now: `SynthSampleSound` drops `vel_low` / `vel_high` (`synth_sample.rs:104-135`); `zone_for_note` picks the first zone covering the key (`synth_sample.rs:138-153`). No test.

Why this audibility: Every factory multisample is velocity layered (198 layers have 2 layers, 17 have 3 or more), so a played note always uses the first matching layer whatever the velocity.

## Higher Goal
Make the fast synth engine sound like the firmware on the factory programs that use this parameter, with the LLE (ARM0 + SHARC) as the reference once SY1SY2 and SMP are driven offline (epic `ns4-lle1`).

## Acceptance Criteria
- [ ] Spec or firmware fact found and recorded in `docs/research/` with Checked, Sources, Question, Implications, Follow-ups: The firmware selection rule: velocity thresholds per zone, any cross-fade between layers, and whether `SmpDynamic` (Natural / No Dyn) changes it. The ARM sample loader `0xC01D710C` and the voice update `0xC01E00AC` are already runnable ([synth-sample-kernel-rule](../docs/research/synth-sample-kernel-rule.md)).
- [ ] LLE trace taken (or recorded as not needed): ARM0 harness note-on of a velocity-layered sample at velocities 20, 64, 110: which stroke id and address the voice record carries; SY / SMP trace of the sample page read.
- [ ] Hardware recording compared (or recorded as not available): The same key at three velocities on one layered program (for example a strings ensemble program), recorded.
- [x] Engine change with a unit test that fails without it and provenance tags (VERIFIED / EMPIRICAL / ASSUMED) on every new constant: Carry the velocity range into `LoadedSynthSample`, choose the zone with `SampleZone::matches`, test with a synthetic two-layer fixture.
- [x] `docs/specs/synth-engine.md` and the audit table updated in the same commit; `python tools/check_tests.py` and the checks of `AGENTS.md` pass

## Out of Scope
Any other gap of the audit; flipping a default without owner approval and a hardware or oracle comparison; committing firmware bytes, bank data or recordings (D20, D128).

## Summary of Changes
Engine part done: `LoadedSynthSample` carries `vel_low` / `vel_high` from the `.nsmp4` map, `SynthSampleSound::zone_for(note, velocity)` selects the layer (hard edge on the file ranges, key-only fallback on a gap, nearest root preferring a velocity match). Tests `synth_sample.rs`, `synth/tests_sample_velocity.rs`. Open (bean stays in progress): the firmware selection rule (hard edge or cross-fade, velocity curve, `SmpDynamic`) needs the ARM0 note-on trace and a recording. Related: `ns4-6zv6`, `ns4-hdqg`.
