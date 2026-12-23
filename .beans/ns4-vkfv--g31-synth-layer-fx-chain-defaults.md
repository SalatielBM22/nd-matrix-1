---
# ns4-vkfv
title: 'Synth audit G31: Per-layer FX chain: engine reverb FDN and Mod 2 / amp stand-ins by default'
status: todo
type: task
priority: normal
created_at: 2026-11-28T20:30:00Z
updated_at: 2026-12-23T00:00:00Z
parent: ns4-lle1
---

## Context
Gap G31 of the fast synth engine audit ([synth-fast-engine-audit](../docs/research/synth-fast-engine-audit.md), bean `ns4-3hga`): Per-layer FX chain: engine reverb FDN and Mod 2 / amp stand-ins by default. Rank 6 of 34: 265 factory programs, 524 sounding layers, audibility 2 of 5, score 530.

Now: Reverb, Amp LP24 / HP24, Ensemble and the delay modes are engine models by default; the firmware reverb ports are VERIFIED against the oracle but off by owner veto; Mod 2 on synth chains borrows the piano unit's words (`fx/firmware_fx.rs:169`, [effects-and-routing](../docs/specs/effects-and-routing.md)).

Why this audibility: Reverb is on in 265 of the synth programs, so any reverb mismatch is heard in most presets; the per-unit size is unknown, and the FX are audited elsewhere, hence 2.

## Higher Goal
Make the fast synth engine sound like the firmware on the factory programs that use this parameter, with the LLE (ARM0 + SHARC) as the reference once SY1SY2 and SMP are driven offline (epic `ns4-lle1`).

## Acceptance Criteria
- [ ] Spec or firmware fact found and recorded in `docs/research/` with Checked, Sources, Question, Implications, Follow-ups: Owner decision on the reverb ports and the Mod 2 per-layer words; both are tracked in the FX notes.
- [ ] LLE trace taken (or recorded as not needed): FX chip is already driven (`fx-oracle-live.md`); a Mod 2 run with the synth layer's own words.
- [ ] Hardware recording compared (or recorded as not available): Existing clips cover CHOR, PUMP, A:25 only: reverb type 3 and 4 (the commonest, 213 and 202 layers) need a recording.
- [ ] Engine change with a unit test that fails without it and provenance tags (VERIFIED / EMPIRICAL / ASSUMED) on every new constant: Out of this audit: see the FX notes; listed here only for the population weight.
- [ ] `docs/specs/synth-engine.md` and the audit table updated in the same commit; `python tools/check_tests.py` and the checks of `AGENTS.md` pass

## Out of Scope
Any other gap of the audit; flipping a default without owner approval and a hardware or oracle comparison; committing firmware bytes, bank data or recordings (D20, D128).

## Summary of Changes
None yet: audit entry only. Related: `docs/research/fx-vs-oracle.md`, `docs/research/fx-reverb-colors.md`.

2026-12-23: the "Now" paragraph is stale. The firmware reverb is the default (D410), and so are LP24 / HP24 (D325), the Mod 2 ports including ENS (`FirmwareFx::ALL`) and the Mod laws (D380). The reverb half of the first criterion is decided. Remaining: Mod 2 on synth chains still uses the piano unit's words ([effects-and-routing](../docs/specs/effects-and-routing.md), ASSUMED), the synth unit's Amp EQ words are not wired, and there is no recording for reverb types 3 and 4. Delay modes: in progress in a parallel session.
