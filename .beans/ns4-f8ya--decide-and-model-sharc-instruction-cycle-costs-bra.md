---
# ns4-f8ya
title: Decide and model SHARC instruction cycle costs (branches, loops, PM reads)
status: in-progress
type: task
priority: high
created_at: 2026-11-29T06:03:52Z
updated_at: 2026-12-04T12:00:00Z
---

**Context**: docs/research/sharc-cycle-costs.md: the model counts 1 cycle per instruction; the CCES simulator counts 4 for a non-delayed branch, 2 for a delayed one, +1 for a flag read after COMP, +1 for a one-instruction loop, +1 for a PM data read, +2 for a dual DM+PM read. Pinned in core/cycle_measured.rs. Belongs under epic ns4-4f1r (PR #755) once merged.

**Higher Goal**: model timings (EMUCLK, TCOUNT, ISR spacing) that match the chip.

**Acceptance Criteria**
- [ ] decide whether the interpreter, JIT and AOT carry a per-instruction cost table (speed cost measured): D278 proposes an opt-in table in the interpreter only (`Core::cycle_costs`); JIT/AOT charging and its speed cost are still open
- [x] probe the remaining stalls (IOP access, L2, mode, DAG, flags, loops, PC stack) and the 21571 table (docs/research/sharc-stall-probes.md; block conflicts, IDLE and the instruction cache still open)
- [ ] cycle_measured.rs KNOWN_21489 / KNOWN_21571 lists shrink to empty or each remaining entry is explained: with the costs on they shrink from 37 to 18 rows (21489) and 56 to 45 (21571), `COSTED_21489` / `COSTED_21571` name the rest
- [x] measure the steady-state per-instruction costs on the 21489 and 21571 simulators (`gen_cost_probe.py`, `cost_steady_*`): the dual-read and PM-read extras are a same-block conflict, not a bus cost

**Measured (PR research/stall-probes)**: SHARC+ costs are larger than the 21489's (jump 8 cold / 4 warm, call+return 22, IOP read 4, L2 read 10, MODE2 write 8, `RTI` 22); recommendation in docs/research/sharc-stall-probes.md (cold branch-class table first, then IOP/L2, MODE/FLAGS, DAG load).

**Out of Scope**: peripheral timing (needs hardware).

**Summary of Changes (draft PR, 2026-12-04)**: `gen_cost_probe.py` + dumps (steady-state loop costs, both simulators); `core/cycle_costs.rs` (opt-in `Core::cycle_costs`: taken jump / call / return, `LCNTR` and `DO UNTIL` entry, same-block `DM`+`PM`, interpreter only) with replays in `cycle_measured.rs`, `cost_steady_measured.rs`, `libdsp_cycles_measured.rs`; D278; research notes and spec section 12. libdsp gap 0.5 to 7.7 % -> 0.3 to 6.3 % below the simulator; most of the deficit is still unexplained (loop-entry context). Golden digests unchanged (flag off). Open: JIT/AOT charging, loop-entry +1 context, cold-pass costs, IOP/L2, flag stall.

## Follow-up results (2026-12-04)

- JIT, uop and AOT tiers fall back to the interpreter when `cycle_costs` is on (guard test `every_tier_entry_counts_the_interpreter_cycles_when_the_costs_are_on`).
- Context probes on the 21489 (`ctx_costs_measured.rs`): loop entry +1 in every context, flag stall +1, in-loop branch costs differ from straight code, dual-read block at least 0xA000 words. Cost table unchanged. 21571 context runs did not finish. See `docs/research/sharc-cycle-costs.md`.
