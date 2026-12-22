---
# ns4-u218
title: SY and SMP FIFO pace census and default proposal
status: completed
type: task
priority: normal
created_at: 2026-12-01T13:57:20Z
updated_at: 2026-12-22T19:06:37Z
parent: ns4-lle1
---

## Context

The SY sample chip is silent in the LLE harness unless `--fifo-pace 1` is set. D136 and D22 need the owner's explicit OK before any default flips.

## Higher Goal

LLE audio parity with the hardware: the SY and SMP chips must start their voices the way the real ARM delivers messages.

## Acceptance Criteria

- [x] About 10 SAMPLE programs run with and without pace and with pace plus bias; numbers recorded (`docs/research/sy-fifo-pace-census.md`).
- [x] The mechanical effect of the pace is described (hypothesis marked as such).
- [x] The golden `SyNode` argument and the golden pace behaviour are answered with a measurement.
- [x] Decision proposal D275 (status proposed, Decided by open).
- [x] Opt-in plumbing only: chip tokens `paceonly` and `unpaced`, with tests.
- [x] Owner decides D275 (flip for SY and SMP, SMP only, or keep opt-in).

## Out of Scope

Flipping any default; the SY index bias (#775, D274); the golden PRs #783 and #784; synth filter, CCES and simulator work.

## Summary of Changes

SY census 11 programs x 3 modes (6 of 10 voice unpaced, 10 of 10 paced, bias changes nothing), SMP census 3 programs x 2 modes (unpaced tap wrong, not silent), golden measurement (silent with pace 1 too), D275 proposal, OQ22 note, tokens `paceonly` and `unpaced`.

Reconciled 2026-12-22 against origin/main: The SY and SMP pace census and the golden measurement are in docs/research/sy-fifo-pace-census.md. The owner accepted D275 on 2026-12-01 and pace 1 is now the default for both chips (crates/nord-sharc/src/runner/live_sy.rs DEFAULT_PACE, bean ns4-qn8j).
