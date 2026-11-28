---
# ns4-lla1
title: 'ARM instruction budget per 24 kHz tick'
status: todo
type: task
priority: high
created_at: 2026-11-28T19:41:19Z
updated_at: 2026-11-28T19:41:19Z
parent: ns4-lle1
---

## Context
Audit rows A01 of [`docs/research/lle-assumptions-audit.md`](../docs/research/lle-assumptions-audit.md).

`LleEngine::step` runs ARM0 for `TICK_INSNS = 200,000` instructions (`crates/nord-lle/src/arm.rs:15,151`) and then one timer IRQ, once per 24 kHz tick (41.67 us). The figure is the Python harness constant of a "1 ms" tick (`tools/arm_steady.py:51`, `docs/specs/arm0-runtime.md:35`). `docs/research/arm0-rust-runtime.md` s5 bounds the hardware at 300 k to 456 k instructions per ms at IPC 1, i.e. 12.5 k to 19 k per tick, so the engine runs 10.5x to 16x above the ceiling (4.8 G instructions/s). Idle skipping hides it; busy stretches do not: the 6.5 M instruction program load takes 33 ticks here against 342 to 520 at the ceiling, so message bursts reach the DSP passes 10x to 16x too fast. `arm-sb-bench` frames a 24 kHz tick as `TICK_INSNS / 24`; the engine does not. `lle-engine-run.md` follow-up 2 (vary `TICK_INSNS`) is not done (the note says "Not varied").

## Higher Goal
No `ASSUMED` tag is left on a constant the LLE output depends on where firmware, a public datasheet, a local recording or a hardware measurement can settle it, so the LLE output matches the real keyboard (epic `ns4-lle1`, audit [`docs/research/lle-assumptions-audit.md`](../docs/research/lle-assumptions-audit.md)).

## Acceptance Criteria
- [ ] `lle_engine_run` runs at 8,333, 12,500, 15,625, 19,000 and 200,000 instructions per tick (`Arm0::tick_insns`); digest, messages per pass and the tick of the first key word are recorded in a data file under `docs/research/data/` and summarised in the audit note
- [ ] `docs/specs/arm0-runtime.md` (per 1 ms) and `docs/specs/lle-engine.md` (per 24 kHz tick) agree on the unit
- [ ] An ARM926EJ-S cycle model of the busy stretches (TRM timings, stated cache assumption) gives a bound per tick, or the note says why it is skipped
- [ ] The default budget is decided and recorded in `docs/DECISIONS.md` (Context, Decision, Why, Alternatives, Impact, Status)
- [ ] A hardware measurement (SPI or UART module clock, or ARM to DSP burst timing during a program recall) is either recorded or listed in `docs/OPEN-QUESTIONS.md` with what it needs
- [ ] Tags at `arm.rs:12`, `boot.rs:32`, `arm_steady.py:51` follow the result
- [ ] Every tag touched is changed in the doc comment next to the item and mirrored in its spec in the same PR (`.agents/rules/provenance-in-code.md`); what stays unresolved moves to `docs/OPEN-QUESTIONS.md`
- [ ] The row is removed from the audit note, or its target tag is recorded there

## Out of Scope
Changing HLE engines. Queue sizing of the real-time producer (`consumer.rs:90`). Speed work on the ARM tiers.
