---
# ns4-urg9
title: 'A:52 Stereo Wah Clav end to end: fast engine vs exact LLE'
status: completed
type: task
priority: normal
created_at: 2026-11-29T00:46:29Z
updated_at: 2026-11-29T01:39:35Z
parent: ns4-lle1
---


## Context
Phase 8 has no WAV comparison fast vs exact LLE: the exact engine renders digital silence on real OS v1.66 images for recalled programs (piano sound unbound, [core+4]==0, PR #738; hw-compare #736). Program under test: factory Stereo Wah Clav (video label A:52), a Clavinet piano program.

## Higher Goal
One program rendered by both engines from the same MIDI, compared with numbers, or the first concrete blocker of the chain with evidence (epic ns4-lle1).

## Acceptance Criteria
- [x] Same deterministic MIDI (clav notes, chord, sustain) through fast engine and exact LLE; WAVs only under git-ignored target/
- [x] RMS/peak/spectrum/envelope/stereo numbers, or a counter-based bisect naming the first break
- [x] docs/research/a52-end-to-end.md, OPEN-QUESTIONS entries, draft PR

## Out of Scope
Fixing the sound bind in product code beyond a minimal proof, DSP parameter changes, committing WAVs, firmware bytes or derived tables.

## Summary of Changes
- `docs/research/a52-end-to-end.md`: fast engine audible (peak -13.1 dBFS, RMS -31.2), exact LLE all zero in 4 configurations; first break = no sound library served and nothing binds (0 of 120 pool objects loaded, select and bind never called, `[core+4]` = 0); second break = `lle_engine_run` without boot stream and volume silent on every program (organ control audible with the new flags).
- `arm_sound_probe` (counters-only ARM probe), `Hook::Count`, `lle_engine_run --cc --boot-log --volume`, `tools/wav_stats.py`, OQ49, OQ50, `lle-engine.md` CLI row.
- No WAV, firmware byte or derived table committed.
