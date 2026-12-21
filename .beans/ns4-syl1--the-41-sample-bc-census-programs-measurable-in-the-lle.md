---
# ns4-syl1
title: The 41 sample_bc census programs measurable in the LLE and compared with the native render
status: completed
type: task
priority: normal
created_at: 2026-12-21T19:00:00Z
updated_at: 2026-12-21T21:30:00Z
parent: ns4-lle1
---

## Context
`lle-silent-causes.csv` classifies 41 of the 351 silent census programs as `sample_bc`: a Sample on layer B or C (or none on A). The SY voice writes frame words 2 to 5, the plain golden `sy-key` reads words 0 and 1. #1005 had no local measurement.

## Higher Goal
Make the native core match the firmware on every factory program, with the LLE as oracle (epic `ns4-lle1`).

## Acceptance Criteria
- [x] Find what a Sample on B or C needs in the LLE (scenario key, layer routing, sample, library, gain): [lle-sy-layers-census](../docs/research/lle-sy-layers-census.md) s2.
- [x] Smallest opt-in census config, default OFF, plain census unchanged and pinned by a test: `tools/lle_sy_layers_census.py`, `tools/tests/test_lle_sy_layers_census.py`.
- [x] Re-run the 41: per program peak, RMS and status in `docs/research/data/lle-sy-layers-census.csv` (41 of 41 compare, the flag moves the host for 39).
- [x] Compare 8 piano-free programs with the native render at note 60 (held gap -13.0 to +5.9 dB; stand-in sample, presence only): note s4.
- [x] Retag the `VERIFIED (code read)` rows of `sample-layers-bc-lle-vs-core.md` without a reproducible check; untick the ROADMAP line until measured.
- [x] Cause table, `docs/specs/lle-engine.md`, decision D400, OQ75 text, ROADMAP updated.
- [ ] Follow-ups: Americana II and J3 Split Special (flag does not move the host), own samples per layer, piano layer for the 10 piano programs.

## Out of Scope
Any default or native audio change; own samples (ns4-jejc); piano (ns4-d83b); the synth tap (#1024) and the `smp` config (#1026).

## Summary of Changes
Opt-in census tool and test, two data files (per-program and generic boot log), research note, D400, spec paragraph, cause-table section 6, ROADMAP and OQ75 text, retag of the #1005 note. No audio change.
