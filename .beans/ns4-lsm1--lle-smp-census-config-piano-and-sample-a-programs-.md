---
# ns4-lsm1
title: 'LLE smp census config: piano and sample-A programs, and the two unexplained synth programs'
status: completed
type: task
priority: high
created_at: 2026-12-21T19:00:00Z
updated_at: 2026-12-21T21:00:00Z
parent: ns4-tg1t
---

**Context**: [lle-silent-programs](../docs/research/lle-silent-programs.md) left 93 piano and 28 sample-A programs silent in the census only because they were played on `pno-key`, and Ghost Melody and Memory Glitch silent with the synth tap and the master clock.

**Higher Goal**: Make as many silent census rows measurable as the existing LLE allows, with the stand-ins named, so the LLE gap list is the real one.

**Acceptance Criteria**
- [x] Opt-in `smp` census config (default off, no native or default change) that plays piano programs with `smp-key`, the SMP bus tap and the program's own `.npno`, and sample-A programs with `sy-key`; the scenario comes from a tested rule (`lle_census_routing.scenario_for`).
- [x] Re-run of the 93 and 28 programs; per-program peak, RMS, status and gap in `docs/research/data/lle-smp-census.csv` (names and numbers only).
- [x] Native versus LLE level gap at note 60 for 8 newly audible piano programs, caveat of the stand-in tap stated.
- [x] Ghost Melody and Memory Glitch traced with the existing LLE tools; evidence and ruled-out list in the note, cause inside the synth key handler recorded as open (OQ83).
- [x] Cause table, spec `docs/specs/lle-engine.md`, decision D395, ROADMAP and OQ updated.

**Out of Scope**: The opt-in synth tap in `lle_golden` (ns4-y6wg), the SMP firmware path (ns4-d83b), SY words 2 to 5 (ns4-jejc), any native default.

**Summary of Changes**: `tools/lle_smp_census.py`, `tools/lle_census_routing.py`, `tools/lle_silent_causes.py update` (columns `smp`, `after`), tests, [lle-smp-census](../docs/research/lle-smp-census.md). 93 of 93 piano and 28 of 28 sample-A programs compare (presence and relative; piano native minus LLE median +7.3 dB). Two programs: the earlier probe bound no sample; the analog layer gets no key word, cause open.
