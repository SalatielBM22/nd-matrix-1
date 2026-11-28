---
# ns4-80z4
title: 'Synth audit G06: Resonance knob scaled by 0.95: peak Q several times too low at high settings'
status: completed
type: task
priority: normal
created_at: 2026-11-28T20:30:00Z
updated_at: 2026-11-28T20:30:00Z
parent: ns4-lle1
---

## Context
Gap G06 of the fast synth engine audit ([synth-fast-engine-audit](../docs/research/synth-fast-engine-audit.md), bean `ns4-3hga`): Resonance knob scaled by 0.95: peak Q several times too low at high settings. Rank 18 of 34: 56 factory programs, 74 sounding layers, audibility 3 of 5, score 168.

Now: The decode multiplies the knob by 0.95 (`cbin/synth_preset.rs:455`, covered only by the blanket 'scales ASSUMED'), then `fw_filter_law.rs:48` maps to table position 64 + 128 (r - 0.5): knob 127 reaches 121.6 instead of 127.999, knob 64 reaches 61.3 instead of 64.5. The oracle test feeds `knob / 127` and skips the decode.

Why this audibility: Maximum resonance Q is several times too low on 56 programs with a knob at 64 or more; the fix needs no hardware, which makes it cheap.

## Higher Goal
Make the fast synth engine sound like the firmware on the factory programs that use this parameter, with the LLE (ARM0 + SHARC) as the reference once SY1SY2 and SMP are driven offline (epic `ns4-lle1`).

## Acceptance Criteria
- [x] Spec or firmware fact found and recorded in `docs/research/` with Checked, Sources, Question, Implications, Follow-ups: Whether the stored value is the knob (then drop 0.95) or something else; can be settled from the ARM word of a recalled program (`tools/arm_*`).
- [x] LLE trace taken (or recorded as not needed): None needed.
- [x] Hardware recording compared (or recorded as not available): not available; recorded in OQ46: Peak height at knob 100 and 127 on one LP24 patch (optional confirmation).
- [x] Engine change with a unit test that fails without it and provenance tags (VERIFIED / EMPIRICAL / ASSUMED) on every new constant: Remove or justify the 0.95 factor; add a test through the decode path; revisit the morph inverse (`synth_morph.rs:218`).
- [x] `docs/specs/synth-engine.md` and the audit table updated in the same commit; `python tools/check_tests.py` and the checks of `AGENTS.md` pass

## Out of Scope
Any other gap of the audit; flipping a default without owner approval and a hardware or oracle comparison; committing firmware bytes, bank data or recordings (D20, D128).

## Summary of Changes
The decode, `pack`, the resonance morph (base, write, inverse) and the usage tool drop the `0.95` scale, so a recalled knob reaches the firmware position `128 knob / 127`. Tests: `cbin/synth_preset.rs` (decode, round trip, table position), `synth/tests_resonance.rs` (finite at 1.0). Spec s4.6 and the audit (section 10) updated. Hardware confirmation of the audible Q stays open (recording at knob 100 and 127). Related: `docs/research/synth-resonance-law.md`, `ns4-rs14`.
