---
# ns4-zyx9
title: 'Synth audit G19: Synth SUSTPED program bit ignored: CC64 never holds synth notes'
status: todo
type: task
priority: high
created_at: 2026-11-28T20:30:00Z
updated_at: 2026-12-23T00:00:00Z
parent: ns4-lle1
---

## Context
Gap G19 of the fast synth engine audit ([synth-fast-engine-audit](../docs/research/synth-fast-engine-audit.md), bean `ns4-3hga`): Synth SUSTPED program bit ignored: CC64 never holds synth notes. Rank 1 of 34: 288 factory programs, 577 sounding layers, audibility 3 of 5, score 864.

Now: The SUSTPED bit is decoded (`cbin/synth_sustain.rs`, 577 of 581 sounding layers set it, the firmware default is on) but `synth_sustain_pedal` and `Stage4Engine::synth_sustain_program` default off (`render_opts.rs:493`, `engine/mod.rs:282`), so CC64 never holds a synth note. Opt-in path tested (`engine/tests_pedals.rs:74`, `tests/real_bank_sustped.rs`).

Why this audibility: Audible whenever CC64 is used with a synth layer, which is common on pads layered with a piano; silent in a render without the pedal.

## Higher Goal
Make the fast synth engine sound like the firmware on the factory programs that use this parameter, with the LLE (ARM0 + SHARC) as the reference once SY1SY2 and SMP are driven offline (epic `ns4-lle1`).

## Acceptance Criteria
- [ ] Spec or firmware fact found and recorded in `docs/research/` with Checked, Sources, Question, Implications, Follow-ups: Which ARM routine consumes `pedals.sustped[4..7]` and what the hold does to the SY voice (release gate deferred, envelope state): untraced ([synth-sustped](../docs/research/synth-sustped.md) s4).
- [ ] LLE trace taken (or recorded as not needed): ARM0 harness: recall a factory program with a synth layer, send CC64 down, key on, key off, CC64 up; read the SY gate and release words (needs SY driven offline).
- [ ] Hardware recording compared (or recorded as not available): One pad program, note held and released with CC64 down, then pedal up: release start time.
- [ ] Engine change with a unit test that fails without it and provenance tags (VERIFIED / EMPIRICAL / ASSUMED) on every new constant: Default `synth_sustain_pedal` to the program bit once the hold semantics are confirmed (owner approval, as for every default flip).
- [ ] `docs/specs/synth-engine.md` and the audit table updated in the same commit; `python tools/check_tests.py` and the checks of `AGENTS.md` pass

## Out of Scope
Any other gap of the audit; flipping a default without owner approval and a hardware or oracle comparison; committing firmware bytes, bank data or recordings (D20, D128).

## Summary of Changes
None yet: audit entry only. Related: `docs/research/synth-sustped.md`, [issue 678](https://github.com/ymatrix1/nd-matrix-1/issues/678).

2026-12-23: the windowed app and the plugin already apply the program bit (`crates/nord-gui/src/firmware_panel/live.rs`, D97a; `crates/nord-plugin/src/lib.rs` `synth_sustain_program`; issue #678). Remaining: the engine and offline render default (still off, owner decision), the ARM hold trace ([synth-sustped](../docs/research/synth-sustped.md) s4) and a recording of the release timing.
