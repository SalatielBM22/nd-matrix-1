---
# ns4-pf1t
title: 'Cut host work per pass in the Tier 1 uop engine'
status: in-progress
type: task
priority: normal
created_at: 2026-11-28T17:30:00Z
updated_at: 2026-11-28T20:00:00Z
parent: ns4-lle1
---

## Context
The Tier 1 uop engine (D260, PR #708) runs the real ORG Core2 pass exactly, but at 4.27 M host instructions per pass, 43.6% of the steps as `INTERP` uops. Real time needs 46.08 us per pass.

## Higher Goal
Real-time bit-exact LLE of the 8 SHARC cores (`ns4-lle1`): every host instruction cut per pass, without changing one bit of the state, brings the budget closer.

## Acceptance Criteria
- [x] Deterministic profile of ORG Core2 and PNO Core2 (v1.68, local only) and of the synthetic program: top handlers, bail-out causes, steps per block (`uop-report --profile`)
- [x] Each change has a before/after deterministic counter (host instructions per pass, callgrind) and keeps `exact_diff`, the fuzz suite and `uop-checked` green
- [x] Stop rule: two consecutive rounds under 5% (rounds 2 and 3: 3.0% and 0.7% on ORG Core2), written down in `docs/specs/sharc-uop.md` section 11.4
- [x] Perf rows of `docs/specs/sharc-uop.md` updated with the counters
- [x] CI green on the PR (11 checks on 774923d; re-run after the review round)

## Out of Scope
The fuzz and verify trees (`core/uop/fuzz`, `core/uop/verify`), `core/aot_*` and `aot2/`; Tier 2; the cost model constants; lowering NOP and long-word moves (spec 11.3.3).

## Summary of Changes
`exec/profile` and `uop-report --profile`; fused move+compute uops (`h_move/fused.rs`, `lower/moves/form.rs`): ORG Core2 -40.5%, PNO Core2 -42.7% host instructions per pass; conditional type 3 and 4 transfers (`h_move/cond.rs`): -3.0% and -4.7%; a fast path for a plain `Ok` in `dispatch::run`: -0.7% and -0.8%. Total -42.8% and -46.0%; ORG Core2 passes G2.
