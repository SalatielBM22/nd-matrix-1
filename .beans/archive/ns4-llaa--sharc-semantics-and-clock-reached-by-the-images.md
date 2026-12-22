---
# ns4-llaa
title: 'SHARC semantics and clock reached by the images'
status: completed
type: task
priority: normal
created_at: 2026-11-28T19:41:19Z
updated_at: 2026-11-28T19:41:19Z
parent: ns4-lle1
---

## Context
Audit rows A14, A15 of [`docs/research/lle-assumptions-audit.md`](../docs/research/lle-assumptions-audit.md).

The SHARC core is census-checked against the 21489 simulator (8,287 forms, 2 of 49,722 differ), but FX, PNO and ORG run on a SHARC+ 2157x and some forms stay `ASSUMED` (`crates/nord-sharc/src/core/alu.rs:90`, `multiplier.rs:59-69`, `reg_moves.rs:51,67`, `moves.rs:13,25,51`, `multifunction.rs:139`, `float.rs:11`, `float_misc.rs:5`, `shifter_bits.rs:41`, `float_conv.rs:3`, `float_mul.rs:14`, `bitfifo.rs`, `stacks.rs:30`, `pcstack.rs:14,20`, `dag_modes.rs:17`, `sysregs.rs:169`, `branch_ext.rs:8`). The cycle model counts one cycle per instruction with a 4-cycle interrupt entry (`core/timer.rs:4,16,18`, `interrupts.rs:32`). Whether any of this reaches the output depends on whether the five images execute those forms and read the clock. OQ37 tracks the 21571 census.

## Higher Goal
No `ASSUMED` tag is left on a constant the LLE output depends on where firmware, a public datasheet, a local recording or a hardware measurement can settle it, so the LLE output matches the real keyboard (epic `ns4-lle1`, audit [`docs/research/lle-assumptions-audit.md`](../docs/research/lle-assumptions-audit.md)).

## Acceptance Criteria
- [x] A static reach scan of the 7 cores lists, per `ASSUMED` form, whether the images contain it and how often; committed as a table
- [x] Reached forms are probed on the 21571 simulator (owner-local, about 0.3 s per case) and tagged VERIFIED or EMPIRICAL, or added to OQ37
- [x] Unreached forms are tagged "unreached by the five images" in the doc comment
- [x] A scan for `TCOUNT`, `TPERIOD`, `EMUCLK`, `MODE2.TIMEN` and the core timer vectors decides whether `timer.rs` and `interrupts.rs:32` are on the output path
- [x] Every tag touched is changed in the doc comment next to the item and mirrored in its spec in the same PR (`.agents/rules/provenance-in-code.md`); what stays unresolved moves to `docs/OPEN-QUESTIONS.md`
- [x] The row is removed from the audit note, or its target tag is recorded there

## Out of Scope
JIT and AOT tiers (`core/uop`, `aot*`). New instruction forms.

## Summary of Changes

Note: [`docs/research/sharc-assumed-forms.md`](../../docs/research/sharc-assumed-forms.md). Reach scan in `census_freq.py --assumed`; edge cases in `assumed_probe.py`; `irq_status_probe.py`; SHARC+ builds of the loop and core probes. Model changes: `FPACK` rounds ties up, `RECIPS` of a too large finite input sets `AUS`. Measured and not modelled (OQ37): SHARC+ arithmetic loops, bit FIFO undefined cases, 40-bit `PX`, the 21571 timer offset. All unreached by the images but the last.
