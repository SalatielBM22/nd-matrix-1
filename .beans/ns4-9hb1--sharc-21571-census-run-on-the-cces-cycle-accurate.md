---
# ns4-9hb1
title: SHARC+ (21571) census run on the CCES cycle-accurate simulator
status: completed
type: task
priority: high
created_at: 2026-11-29T05:42:51Z
updated_at: 2026-11-29T05:42:51Z
parent: ns4-4f1r
---

**Context**: The instruction-by-instruction census against the simulator ran on the ADSP-21489 only; the SHARC+ (21571) behaviour of the five fixed-point shapes is not measured (docs/research/sharc-census-diff.md follow-ups). About 4 h with 'sim_run.py --target 21571' (C-runtime start-up about 140 s), fixture census21_fixture.txt, gen_census_probe.py --plus.

**Higher Goal**: promote ASSUMED model facts to VERIFIED with CCES before the trial ends.

**Acceptance Criteria**
- [x] census run on the 21571 simulator, result dump committed (`docs/research/sharc-seq/census21_report.txt`, all 49,722 cases)
- [x] differences versus the 21489 model listed and recorded (320 of 49,722, 88 shapes, 7 groups; not fixed: no model code in that session, see docs/research/sharc-plus-census.md)
- [x] docs/research/sharc-census-diff.md follow-up updated

**Out of Scope**: 21489 census (done); firmware use of SHARC+ images beyond the census

**Summary of Changes**: Ran the full census on the ADSP-21571 simulator (14 shards, about 18 min after the 140 s start-up, no HALT). With the SHARC+ masks the model differs on 320 of 49,722 cases (88 shapes): multiplier+ALU+dual-memory flags (219), NaN float multiply result (32), I7 modify sets STKY bit 17 (31), SIMD MR read twin (13), probe-memory artefact (12), conditional shifter immediates (7), STKYx LW (6). Findings: docs/research/sharc-plus-census.md; census_diff.py --plus-model. Follow-up fixes need census_probe.py --target 21571 per group.

