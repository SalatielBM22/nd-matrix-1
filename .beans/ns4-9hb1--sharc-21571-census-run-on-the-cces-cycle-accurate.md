---
# ns4-9hb1
title: SHARC+ (21571) census run on the CCES cycle-accurate simulator
status: todo
type: task
priority: high
created_at: 2026-11-29T05:42:51Z
updated_at: 2026-11-29T05:42:51Z
parent: ns4-4f1r
---

**Context**: The instruction-by-instruction census against the simulator ran on the ADSP-21489 only; the SHARC+ (21571) behaviour of the five fixed-point shapes is not measured (docs/research/sharc-census-diff.md follow-ups). About 4 h with 'sim_run.py --target 21571' (C-runtime start-up about 140 s), fixture census21_fixture.txt, gen_census_probe.py --plus.

**Higher Goal**: promote ASSUMED model facts to VERIFIED with CCES before the trial ends.

**Acceptance Criteria**
- [ ] census run on the 21571 simulator, result dump committed
- [ ] differences versus the 21489 model listed and either fixed (with test) or recorded
- [ ] docs/research/sharc-census-diff.md follow-up updated

**Out of Scope**: 21489 census (done); firmware use of SHARC+ images beyond the census

**Summary of Changes**: (fill in on completion)
