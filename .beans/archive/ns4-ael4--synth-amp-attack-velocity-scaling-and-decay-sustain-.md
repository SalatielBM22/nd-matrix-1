---
# ns4-ael4
title: Synth amp attack velocity scaling and decay sustain against the oracle
status: completed
type: task
priority: normal
created_at: 2026-11-21T20:00:00Z
updated_at: 2026-12-22T19:06:37Z
---

## Context
D200 (PR #571) left two oracle facts recorded but not implemented: the amp attack velocity scaling (`word * g / 127`, EMPIRICAL) and the decay sustain level 0.5.

## Higher Goal
Native synth envelope equals the ORG core 2 oracle (audio-remaining row 3).

## Acceptance Criteria
- [x] Amp attack law verified with the oracle on keys 36 / 60 / 84 and 9 key bytes; EMPIRICAL upgraded to VERIFIED with the corrected law `floor(w G / 128)`
- [x] Decay sustain verified (0.5000 on both chains), ARM write check
- [x] Opt-in `--synth-fw-adr-law` in native with per-program native vs oracle numbers
- [x] Tests, research note, DECISIONS D210, spec `synth-engine.md` 4.8
- [x] CI green, PR merged

## Out of Scope
Default flips; the settled decay / release table; LFO and input gain into the cutoff (another session).

## Summary of Changes
See `docs/research/synth-env-law.md` and D210.

Reconciled 2026-12-22 against origin/main: The opt-in --synth-fw-adr-law ships the oracle amp attack law floor(w G / 128) and the 0.5 decay sustain (crates/nord-core/src/synth/fw_adr_law.rs, tests_fw_adr_law.rs). Evidence and per-program numbers are in docs/research/synth-env-law.md, decision D210 and docs/specs/synth-engine.md section 4.8. Merged as PR 581; defaults unchanged.

Note: D210 status still reads 'proposed'. PR 1153 later kept the 0.5 floor off the amp in the opt-in law (D1153).
