---
# ns4-pc84
title: 'LLE program census: core versus LLE over the 384 factory programs'
status: completed
type: task
priority: normal
created_at: 2026-12-21T00:00:00Z
updated_at: 2026-12-21T01:30:00Z
parent: ns4-tg1t
---

**Context**: [lle-parity-census](docs/research/lle-parity-census.md) compared one program per lane. This task runs the same core-versus-LLE comparison (same note, same MIDI) over all 384 factory programs of the v1.66 bank and ranks them.

**Higher Goal**: know, per engine type, which programs the native core is farthest from the firmware (LLE as oracle) and which cannot be compared yet, so the next LLE lane work is ordered by reach.

**Acceptance Criteria**
- [x] Every one of the 384 programs run through `lle_golden` and `ns4 render-patch` (535 LLE rows incl. organ `route` and sample `sy-key`).
- [x] Derived-numbers CSV with worst band, level, onset, decay, engine, FX on or off and cause: `docs/research/data/lle-program-census.csv`.
- [x] Research note with the ranked table, grouping by cause, top three per engine type, and what could not be run: `docs/research/lle-program-census-384.md`.
- [x] `tools/lle_program_census.py` with unit tests; AGENTS.md Python gates pass.
- [ ] Re-run after the synth lane (ns4-y6wg), FX install (ns4-xic0) and sample layers B and C (ns4-jejc) land.

**Out of Scope**: any audio default or `crates/nord-core` change (D22), piano with the SMP bus tap per program, sample programs with their own sample, OS v1.68, audio or firmware bytes in the repository (D20, D128).

**Summary of Changes**: 33 of 384 programs (all with an organ layer) sound at the LLE and are compared: worst band median 31.4 dB (max 54.8, `B3 70s Rock`), almost all in the 2 to 16 kHz bands, lane level native minus LLE median +6.3 dB, host +28.9 dB when audible (host silent for 18 of 33 in the plain config). Synth (161 programs) and piano-only (83) have no LLE number; sample rows use a stand-in sample and are not a parity claim.
