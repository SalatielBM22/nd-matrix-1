---
# ns4-ibvi
title: SHARC+ census, firmware site counts for the 88 shapes
status: completed
type: task
priority: normal
created_at: 2026-11-30T21:05:17Z
updated_at: 2026-12-04T17:15:15Z
parent: ns4-4f1r
---


**Context**: Split from ns4-c21d, which closed the 320 census differences but left its last criterion unticked. docs/research/sharc-plus-census.md ("Which differences can reach firmware") says `census_freq.py` was not rerun against the 88 shapes.

**Higher Goal**: Know which SHARC+ census shapes the FX, PNO and ORG firmware actually executes (OQ37), so the engine follow-up is sized.

**Acceptance Criteria**
- [x] `census_freq.py` counts and sites for the 88 shapes, per group (group 1: 219 cases, 38 shapes first)
- [x] `NS4_SITE_HITS` run over the shapes that occur in the images: which sites run in a real pass
- [x] results in docs/research/sharc-plus-census.md and OQ37

**Out of Scope**: model changes; the JIT/AOT/uop port.

## Summary of Changes
- `docs/research/sharc-seq/census_freq.py --plus [--sites DIR]` counts the 88 shapes (exact and rule class per group, per image core); `plus_census_shapes.txt` holds the 88 keys with their group; `census_site_hits.py` joins the site lists with `NS4_SITE_HITS` output.
- Result in `docs/research/sharc-plus-census.md`: 3 shapes not in the images, 64 in the images and not executed by the runs, 21 executed (group 1: 12 shapes, 22 PNO core 1 sites, 1,208 executions per pass). Groups 6 and 7 never ran; 0 of 174 firmware `LSHIFT`/`ASHIFT` immediates have the changed count form.
- Runs: `sharc-pass`, `sharc-sys`, `sharc-fxlive`, `lle_engine_run` per chip with `NS4_SITE_HITS` (interpreter). `census_regress` replay 7 of 7 passes, so the interpreter matches the simulator on the executed shapes.
- OQ37 updated. No model code changed. Open: FX stage passes, keys on the shared ORG/PNO core 2 block, a recalled program as driver.
