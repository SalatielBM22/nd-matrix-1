---
# ns4-lla1
title: 'ARM instruction budget per 24 kHz tick'
status: in-progress
type: task
priority: high
created_at: 2026-11-28T19:41:19Z
updated_at: 2026-11-28T22:40:00Z
parent: ns4-lle1
---

## Context
Audit rows A01 of [`docs/research/lle-assumptions-audit.md`](../docs/research/lle-assumptions-audit.md).

`LleEngine::step` runs ARM0 for `TICK_INSNS = 200,000` instructions (`crates/nord-lle/src/arm.rs:15,151`) and then one timer IRQ, once per 24 kHz tick (41.67 us). The figure is the Python harness constant of a "1 ms" tick (`tools/arm_steady.py:51`, `docs/specs/arm0-runtime.md:35`). `docs/research/arm0-rust-runtime.md` s5 bounds the hardware at 300 k to 456 k instructions per ms at IPC 1, i.e. 12.5 k to 19 k per tick, so the engine runs 10.5x to 16x above the ceiling (4.8 G instructions/s). Idle skipping hides it; busy stretches do not: the 6.5 M instruction program load takes 33 ticks here against 342 to 520 at the ceiling, so message bursts reach the DSP passes 10x to 16x too fast. `arm-sb-bench` frames a 24 kHz tick as `TICK_INSNS / 24`; the engine does not. `lle-engine-run.md` follow-up 2 (vary `TICK_INSNS`) is not done (the note says "Not varied").

## Higher Goal
No `ASSUMED` tag is left on a constant the LLE output depends on where firmware, a public datasheet, a local recording or a hardware measurement can settle it, so the LLE output matches the real keyboard (epic `ns4-lle1`, audit [`docs/research/lle-assumptions-audit.md`](../docs/research/lle-assumptions-audit.md)).

## Acceptance Criteria
- [x] `lle_engine_run --tick-budget` runs at 8,333, 12,500, 15,625, 19,000 and 200,000 instructions per tick; digest (full and per part), messages and their delivery pass are in `docs/research/data/lle-engine-run-tick-budget-v168.txt` and the audit row. The tick of the first key word does not exist: no key word reaches a DSP yet (A02)
- [x] `docs/specs/arm0-runtime.md` (per 1 ms) and `docs/specs/lle-engine.md` (per 24 kHz tick) agree on the unit (both name the two framings, D268)
- [x] Cycle model: skipped, with the reason (cache state and wait states unknown, so it would carry the same ASSUMED label); a CPI ladder replaces it (`docs/research/arm-tick-budget.md` s2)
- [ ] The default budget is decided and recorded in `docs/DECISIONS.md`: D268 is **proposed** (selectable, default stays legacy); acceptance and the flip of `DEFAULT_TICK_BUDGET` are the owner's
- [x] A hardware measurement is listed in `docs/OPEN-QUESTIONS.md` with what it needs (OQ47: PLL0 and CPI; OQ48: the long handlers)
- [x] Tags at `arm.rs`, `boot.rs` (`CHUNK`), `arm_steady.py` follow the result
- [x] Every tag touched is changed in the doc comment next to the item and mirrored in its spec in the same PR (`.agents/rules/provenance-in-code.md`); what stays unresolved moves to `docs/OPEN-QUESTIONS.md`
- [x] The row is kept in the audit note with its result and the target tag recorded (clock and CPI stay open until OQ47)

## Out of Scope
Changing HLE engines. Queue sizing of the real-time producer (`consumer.rs:90`). Speed work on the ARM tiers.

## Summary of Changes
- Firmware (OS v1.68): tick is 24 kHz (`PRD34 = 1,000`, VERIFIED); PLL0 not seen programmed by the update (0 stores in one boot); the firmware names 456 MHz and 228 MHz only. Ceiling 19,000 instructions per tick at CPI 1, 200,000 is 10.5 x that (`docs/research/arm-tick-budget.md`).
- `crates/nord-lle/src/tick_budget.rs` (`TickBudget`, one tested derivation), `Arm0::set_tick_budget`, `lle_engine_run --tick-budget`; default unchanged (legacy), pinned by a test.
- `arm-tick-census` (`scan`, `run`): clock integers and a store census of the clock, timer, SPI, UART and I2C windows (`machine/regtrace.rs`), and the instructions the firmware needs per tick at five budgets; counters only.
- `LleEngine::digest_parts`, `delivery_digest`, `content_digest`, `delivery_passes`: which part of the digest a budget moves.
- Result: idle and keys need a median 4.7 k per tick; the 6.5 M instruction load stretch is the only place the budget decides timing (last decile of its messages 2.4 x to 4.5 x later); host audio (silent) is unchanged, 5 of 7 core digests change.
- Required `lle-gates` changes (PR 706, not edited) are listed in the research note s5.
- Open: D268 acceptance and the default flip, OQ47 (PLL0 and CPI), OQ48 (handlers of up to 98 k instructions).
- 2026-12-21 (D460): `TIMER_HZ` retagged `VERIFIED` (firmware-declared 24 MHz `AUXCLK`); `CPU_HZ` stays `ASSUMED`. Budget ladder rerun on OS v1.68: order and content move, six of eight core digests move ([audit s5](../docs/research/lle-assumption-audit.md)). The open box is the owner's D268 decision.
