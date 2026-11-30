---
# ns4-c21d
title: "SHARC+ census differences (320 cases): probe and fix"
status: completed
type: task
priority: high
created_at: 2026-11-29T09:00:00Z
updated_at: 2026-11-29T12:00:00Z
parent: ns4-4f1r
---

**Context**: The ADSP-21571 census (ns4-9hb1) found 320 of 49,722 cases, 88 shapes, where the Rust model with SHARC+ masks differs from the CCES simulator. The CCES trial is ending, so the probes ran first.

**Higher Goal**: Every instruction the SHARC+ images use executes like the SHARC+ simulator (OQ37).

**Acceptance Criteria**
- [x] the 88 shapes grouped by cause with case counts from real output
- [x] one probe set per group run on the 21571 simulator (3,264 cases)
- [x] model fixed where a probe measures the rule (groups 1, 2, 3, 6, 7), gated on `sharc_plus`, tagged VERIFIED/ASSUMED
- [x] regression fixtures replayed by `census_regress.rs` (`plus_census_*`, `plus_probe_*`) and unit tests per change
- [x] unexplained points listed in docs/research/sharc-plus-census.md and OQ37
- [x] firmware site counts for the 88 shapes (`census_freq.py`, `NS4_SITE_HITS`): moved to bean ns4-ibvi (2026-11-30, not done here)

**Out of Scope**: JIT/AOT/uop engines (bean ns4-nide); stores to ASTAT/STKY; the 21489 rules.

**Summary of Changes**: Groups 1 (219 cases, dual-memory multiplier+ALU flags), 2 (NaN product sign), 3 (CB7S/CB15S with L=0, both STKY), 6 (12-bit-style shift count, bit-22 no-op) and 7 (ASTAT/STKY loads) fixed; groups 4 (unloaded PEy MR) and 5 (address past the scratch table) are probe artefacts now excluded in `census_diff.py`. Details: docs/research/sharc-plus-census.md.
