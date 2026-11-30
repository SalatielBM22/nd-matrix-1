---
# ns4-ibvi
title: SHARC+ census, firmware site counts for the 88 shapes
status: todo
type: task
created_at: 2026-11-30T21:05:17Z
updated_at: 2026-11-30T21:05:17Z
parent: ns4-4f1r
---

**Context**: Split from ns4-c21d, which closed the 320 census differences but left its last criterion unticked. docs/research/sharc-plus-census.md ("Which differences can reach firmware") says `census_freq.py` was not rerun against the 88 shapes.

**Higher Goal**: Know which SHARC+ census shapes the FX, PNO and ORG firmware actually executes (OQ37), so the engine follow-up is sized.

**Acceptance Criteria**
- [ ] `census_freq.py` counts and sites for the 88 shapes, per group (group 1: 219 cases, 38 shapes first)
- [ ] `NS4_SITE_HITS` run over the shapes that occur in the images: which sites run in a real pass
- [ ] results in docs/research/sharc-plus-census.md and OQ37

**Out of Scope**: model changes; the JIT/AOT/uop port.

**Summary of Changes**: (open)
