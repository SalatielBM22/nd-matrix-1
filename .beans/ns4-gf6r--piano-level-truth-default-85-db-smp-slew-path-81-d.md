---
# ns4-gf6r
title: 'Piano level truth: default +8.5 dB, SMP slew path -8.1 dB on Velvet'
status: in-progress
type: task
priority: normal
created_at: 2026-12-18T22:05:13Z
updated_at: 2026-12-18T22:05:29Z
parent: ns4-4qrk
---

**Context**: firmware-parity-audit s3.2: --piano-slew-fw moves 140 programs by a median -14.5 dB; the Velvet clip lies between default and slew (D72, OQ20).

**Higher Goal**: a piano level path with a verified receiver scale.

**Acceptance Criteria**
- [ ] LLE or firmware run that fixes the receiver scale between the SMP stream and the DAC (not done: the missing +13 dB stage is the follow-up; OQ20 narrowed)
- [x] Clips reconciled by replay velocity: the +8.5 dB was uniform 100; six clips at played velocities within 3.4 dB
- [x] Decision recorded in DECISIONS.md (D329), OQ20 narrowed

**Out of Scope**: pedal and Touch laws (already default).

## Summary of Changes

- [piano-level-decomposition](../docs/research/piano-level-decomposition.md): stage table, six-clip numbers, guard verdicts; D329 (no default flips, 0 of 384 programs move).
- `tools/piano_level_guard.py` + tests: the D22 guard for piano level flips; `docs/research/data/piano-level-clips.json`.
- Audit doc, OQ20 and `docs/specs/piano-engine.md` corrected.
- Follow-up: the +13 dB stage between the SMP gain words and the DAC.
