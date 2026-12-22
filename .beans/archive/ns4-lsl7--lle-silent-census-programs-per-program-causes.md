---
# ns4-lsl7
title: 'LLE-silent census programs: per-program causes'
status: completed
type: task
priority: high
created_at: 2026-12-21T18:00:00Z
updated_at: 2026-12-22T19:06:37Z
parent: ns4-tg1t
---

**Context**: The program census (#1003) renders 535 rows; 351 of 384 programs are silent in the plain LLE configuration, with only a lane-level cause guess.

**Higher Goal**: Fix the LLE where it is silent, in the order of programs reached.

**Acceptance Criteria**
- [x] Census re-run locally: statuses identical (plain 351 silent / 33 compared, route 27 / 11, sy 97 / 16).
- [x] Every silent program classified by layer kinds and missing lane in `docs/research/data/lle-silent-causes.csv`, with tool and tests.
- [x] Largest group (synth) probed with the existing `--synth-tap` and `--master-clock`; owner named.
- [x] Research note `docs/research/lle-silent-programs.md`.

**Out of Scope**: Changing any default; wiring a synth tap into `lle_golden` (owner ns4-y6wg); sample B and C routing (ns4-jejc); piano (ns4-d83b).

**Summary of Changes**: `tools/lle_silent_causes.py` (+ tests), `docs/research/data/lle-silent-causes.csv`, `docs/research/lle-silent-programs.md`, D375.

## Summary of Changes
Reconciled 2026-12-22 against origin/main: The census rerun reproduced the statuses and every silent program is classified in `docs/research/data/lle-silent-causes.csv` by `tools/lle_silent_causes.py` (with tests). The synth tap probe and the owner of the largest group are in `docs/research/lle-silent-programs.md` (D375).
