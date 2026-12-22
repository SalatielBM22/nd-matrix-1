# SHARC uop engine (D260)

Status: **Tier 1 integrated (wave 2), Tier 2 native blocks with inline fixed ALU, move and jump families (section 12)**. The module tree, types, driver, invalidation, verification harness, gate tooling and the float, fixed, move and flow families exist and are tested against `Core::step`; an instruction no family takes is an `Interp` uop, which is bit-exact by construction. Tier 2 (feature `uop-native`) compiles each block to one Cranelift function; the float family, register promotion and the translation worker are still not native. Tier 1 perf rounds 1 to 3 are in section 11 (ORG Core2 host instructions per pass -42.8%). Design, scores and work packages: [sharc-compiler-design](../research/sharc-compiler-design.md). Decision: [D260](../decisions/D260-two-tier-exact-uop-engine-for-sharc-lle-a-predecoded-uop.md) (proposed).

Code: `crates/nord-sharc/src/core/uop/`, `runner/uop_pass/`, `runner/pass_sched/`, `runner/uop_report/`, `crates/nord-tools/src/bin/uop_report.rs` (+ `uop_report/`), `crates/nord-tools/src/bin/lle_sharc_bench.rs`, `tools/uop_gates.py`.

## 1. Scope and invariants

| Rule | Where pinned |
|---|---|
| `Core::step` is the only oracle. The engine reproduces its state at a uop boundary on every exit. | `verify/compare.rs` (`exact_diff`, 51 named fields) |
| Off by default. A core that never calls `enable_uop` behaves as before; `uop_try` returns false. | `hook_is_noop_when_disabled`, `engine_default_is_interp` |
| No instruction is guessed. Anything the lowering does not model is an `Interp` uop (runs the interpreter body verbatim). | `lower/mod.rs` `lower_insn` |
| No allocation, lock or I/O in `uop_try`, `run_block`, handlers, `lean_pass_uop`, revalidation and `drop_block` (`install` reserves `dropped`). `uop_maintain` may allocate and runs only after a program change or overlay load. | gate G2 (`maintain_calls == 0`, `smc == 0`), `count_alloc` tests |
| `INTERP` runs `exec_cached` verbatim: it materializes before the call, signals `Jump` when `core.pc != u.b`, checks `RF_SMC` after a store, re-checks `due`, counts `steps_interp_uop`. | header of `exec/h_core.rs`, design 4.5 rule 5 |
| `stop_pc` (the pass idle pc) is a block start, never an interior pc; `uop_begin_pass` repairs a late one. A cut never separates a delayed branch from its owed slots. `Core::enable_uop` saves the stop pc across `disable_uop` and restores it before it translates, so the first translation honours it (a stop pc set before arming gives the same build as arming alone); `uop_maintain` keeps it for every retranslation. | header of `lower/cut.rs`, design P7; `arming_cuts_the_first_translation_at_the_idle_pc_which_a_bare_enable_does_not`, `the_stop_pc_set_at_arming_cuts_the_retranslation_too` |
| No firmware bytes or derived tables in git (D20, D128). Census replay reads the committed hardware-measured cases only. | `tools/check_fw_derived.py` |
| Feature `uop-native = ["jit"]` (Tier 2, Cranelift) is not in `default`. | `crates/nord-sharc/Cargo.toml` |

## 2. Types (`types.rs`)

| Item | Definition |
|---|---|
| `Uop` | 16 bytes, `repr(C, align(16))`: `h:u16` handler index, `steps:u8` (0 for the second uop of one instruction, 2 or 3 fused), `flags:u8` (`UF_FIN`, `UF_CB`, `UF_LAST`), `a:u32`, `b:u32`, `pc:u32` (short words, first covered instruction). Test `uop_is_16_bytes`. |
| `Handler` | `unsafe extern "C" fn(*mut UopCtx, *const Uop) -> u32`, returns an `Exit` code. |
| `Exit` | `Ok, Jump, Fault, Guard, Smc, Slow`. `Slow` = a uop does not fit the event room; the driver finishes with `Core::step`. |
| `UopKind` ranges | `0x000` core (`NOP`, `INTERP`, `FIN`, `BAIL`), `0x100` float, `0x200` fixed, `0x300` move, `0x400` flow, `MAX = 0x500`. A family adds constants in its own file only. |
| `Block` | `pc`, `last_pc` (last instruction), `end_pc` (pc after it: the fall-through successor), uop range, static step budget, cumulative steps per uop boundary, `simd`, `isa`, `code_hash` (`lower::decode::code_hash(core, pc, end_pc)`), `poisoned`, `native` slot, `Link`s. |
| `GuardClass`, `Footprint` | entry-guard classes and the state a block reads or writes (parallel-probe seed, not used yet). |

## 3. State and API

| Item | Role |
|---|---|
| `UopRun` (in `Core`, by value) | `active`, `flags` (`RF_SMC`, shadow, trace), `dirty` (u64, bit k = word k of the `CodePages` bitmap), `CodePages` (256 short words per page, 4096 pages from short word `0x10_0000`), `UopStats`, stop pc, pending fault. Allocation-free to construct. |
| `UopHot` (boxed, taken out during `uop_try`) | blocks, uop arena, `pcmaps` (one `PcMap` per PEy mode; `pcmap(simd)`), `page_blocks`, `dropped`, `epoch`, handler table. |
| `Core::enable_uop(cfg, ranges)` | validates the request (native needs the feature; ranges inside the code window), translates, installs, marks pages, arms the hooks. |
| `disable_uop`, `uop_enabled`, `uop_stats`, `uop_reset_stats` | lifecycle and counters. |
| `uop_try(limit) -> bool` | a chain of blocks from `pc` (`drive/chain.rs`): revalidate dirty pages, find the block (cached `Link` while its epoch is current, else the pc map of `core.simd()`), entry guard (a failing row is counted for the first block of the call only), run, count; continues after `Ok`, `Jump` and `Smc` unless `pc == stop_pc`, no step ran or a fault is pending. False means no step ran and the caller runs one `Core::step` (`steps_core_step += 1`); a `Slow` or `Guard` exit with no progress in a later block of the chain is replayed by the driver, so each exit is counted once. A `Fault` from a fast handler is replayed through `Core::step` (the interpreter's fault and partial effects); `Interp` stores its own. |
| `run_uop(n)` | `Core::run` with the hook; fault returned like `run`. |
| `uop_begin_pass(idle_pc)`, `uop_take_fault`, `uop_set_stop_pc` | pass runner support. |
| `uop_note_write(first_short, count)`, `uop_note_all()` | called from `invalidate_sram_cache` and `invalidate_code_cache`; early return while `uop_run.active` is false. |
| `uop_revalidate_dirty`, `uop_maintain`, `uop_needs_maintenance`, `uop_dirty` | invalidation (section 5). |
| `uop_maintain_async(&mut Service)`, `uop_submit_dropped`, `uop_collect`, `uop_install_done` | the same through the translation service; the caller owns the `Service` (the frozen state types have no slot for one). |
| `lean_pass_uop`, `lean_pass_uop_checked` | pass loops (`runner/uop_pass/`: `mod.rs` the engine loop, `checked.rs` the interpreter replay with `shadowed_with`, `diff_of`, `checked_with`; `*_entries` forms report each block entry to a callback for the histogram; `engines.rs` the engine names and `arm_for`). The checked tests get a wrong engine from a test-only hook (`support::mark_wrong_engine`): the engine equals the interpreter, so without a wrong one no test could show that a check sees a difference. |
| `run_ticks`, `run_ticks_with` | threaded pass scheduler (`runner/pass_sched/`). A panic in a core's pass stops every core at once (shared abort flag) and returns `Err("core NAME panicked in pass N: ...")`; the bench exits non-zero. `CoreSeries::uop_at_warmup` is the counter snapshot taken when the first measured pass starts. |
| `Engine::{Uop, UopChecked, UopNative}` | census and pass-scheduler selection; `#[default] Interp`. |
| `uop_profile_begin`, `uop_profile_end -> UopProfile` | dispatch profile of a run (section 11.1): the handler table is wrapped on request, one profile per thread, never in a timed run. |

## 4. Entry guard and event split

A block runs only when all of these hold; else `Exit::Guard` and one `Core::step`. Rows map to `UopStats.guard_fail[row]`, names in `lower/guard.rs::name`.

| Row | Condition |
|---|---|
| Steps | `room = min(limit, irq.due) - steps` is not 0 (a block longer than `room` runs the checked loop, which exits `Slow` at the first uop that does not fit) |
| Window | `irq.window_len == 0`, `!irq.idle`. `irq.stall` is not tested: it is the cumulative cycle offset (`cycles() = steps + stall`; interrupt entry and IDLE wake-up add to it, nothing clears it), so testing it would send every block after the first interrupt to `Core::step`. Same choice as `aot_try`; pinned by `blocks_keep_running_after_the_first_interrupt_and_stay_equal_to_the_interpreter` |
| Pending | `pending.is_none()` |
| Loop | no active `LoopFrame` ends inside the block |
| Simd | `core.simd() == block.simd`; the driver already looks the pc up in the map of `core.simd()` (both PEy variants of every range are translated: ORG Core2 runs 5,584 of 5,953 steps with PEy on), so this row is a safety net |
| Hooks | `trace.is_none() && site_hits.is_empty()` |
| Cb | `cb_wrap == 0` unless the block has `UF_CB` uops |
| Arith | no arithmetic-interrupt enable unless the block cannot raise one |
| Valid | `!block.poisoned`, ISA at pc equals `block.isa` |

Event split (`exec/event.rs`, `exec/dispatch.rs`): `Core::step` looks at the controller only when `steps >= irq.due`, so a block entered at `steps` may run `due - steps` steps unchecked. A handler that may poke the controller (`INTERP`, the wrap latch, `finish_step`) lowers `ctx.room` to `event::due_room`; the dispatch loop re-checks the room after every uop and runs the rest of the block checked, so the first uop that no longer fits exits `Slow` in front of itself and the interpreter prologue sees the event at the step where it would have seen it. This replaces "the uop ends with `return Slow`" of design 4.5 rule 4: `Slow` means the uop did not run, so a uop that ran cannot return it. Every exit materializes `pc` and `steps` at the uop boundary (`exec/exit.rs`).

For the families (W2-MOVE generic memory outside the SRAM windows and peripheral access, W2-FLOW `Sys` terminators, everything that reaches `poke_irq`): a handler that mutated state returns `Ok` (or `Jump`/`Smc`) and lowers `ctx.room` through `event::due_room`; it never returns `Slow` after a write. A `Slow` is handed to `Core::step` as "the uop did not run" (`drive/chain.rs`), so a handler that returned it after mutating would run that instruction twice. The handler-level recipe of P8 catches it: a bailing handler must leave the core equal to the interpreter state before the instruction.

Events raised inside a block follow design section 7.3: a system-register write is a block terminator; a peripheral access re-checks `irq.due` after the access; the I7/I15 wrap latch is processed by `UF_CB` uops; `IDLE` runs through the interpreter body.

## 4a. Step accounting

Decision (the `StepCount` question of the fuzz review): the engine's step count matches `Core::step` at every block exit, and its own counters count each step once.

| Quantity | Rule | Pinned by |
|---|---|---|
| `core.steps` after any exit (block end, `Slow`, `Guard`, `Jump`, `Smc`, a cut by the step limit) | equals the interpreter's after the same number of steps; every exit materializes `steps` from `ctx.done` | `exact_diff` field `steps` after every slice of every fuzz case; `fuzz/splits.rs` and `verify/sweep.rs` cut every block at every uop boundary; `verify/lockstep.rs::lockstep_pass` compares every chunk of a firmware pass; the wrong handler that adds to `ctx.done` is seen as `steps` (`mutants.rs`) |
| `UopStats.steps_uop + UopStats.steps_core_step` | equals the steps the core ran. A faulting step is not a step of the core (the interpreter leaves `steps` where it was) but the `Core::step` path counts the call before it knows, so a run that ended in `f` faults counts between 0 and `f` more; a fault inside an `Interp` uop is not counted | `fuzz/driver.rs::step_accounting`, asserted for every case of every sweep; its unit test feeds it an off-by-one, a lost step and one fault too many |
| `Mutant::StepCount` (adds to `core.steps` after the handler) | dead in the engine: every exit rewrites `steps` from the context. It is seen at the handler level (`perturb` names the field `steps`) and as the `ctx.done` miscount above | `fuzz/mutants.rs::a_handler_that_miscounts_the_context_steps_is_seen_as_the_step_count` |

The shadow check (`verify/shadow.rs`) replays `core.steps - steps0` steps and, when the engine run ended in a fault, the faulting step too: that step ran its prologue (it refreshed the cached deadline `irq.due`, which `exact_diff` compares) before the fault. Before this was fixed a correct engine showed an `irq_due` mismatch after any run that ended in a fault following an exception-raising instruction (fuzz finding 1; the engine was right).

## 5. Invalidation

1. `uop_note_write` ORs the bitmap words a write touches into `uop_run.dirty` and, when the write hits a code page, sets `RF_SMC` and counts `smc`; `uop_note_all` marks everything. Both hooks use `Core::uop_run` only, never `UopHot`.
2. A store handler checks `uop_run.flags` once after the write; `RF_SMC` returns `Exit::Smc` after the store completed.
3. At the next block entry (`uop_chain`), `uop_revalidate_dirty` walks the blocks registered on the pages of the dirty bitmap words and recomputes `lower::decode::code_hash` over `block.pc..block.end_pc` (the function the translator stored). A block whose hash still matches is kept, so an overlay that reloads identical code and a data store into the page of a block cost a compare (P6). The others are dropped: tombstone, clear the `PcMap` entries, push `(pc, last_pc + 3)` to `dropped`, `epoch += 1`. The walk is in place and allocates nothing (P14); `drop_block` pushes into capacity `UopHot::install` reserved.
4. Dropped ranges run in the interpreter; `uop_maintain` (pass boundary, only when `uop_needs_maintenance()`) merges them, retranslates and installs them, and compacts the tombstones once there are at least 8 (ASSUMED) and more than live blocks: the arena, block list, pc maps, page lists and links are rebuilt and `epoch` moves. Retranslation keeps the stop pc. Every block installed after `enable_uop` (this path, the worker's answers and the ISA-mode branch of `uop_submit_dropped`) goes through `Core::uop_install_marked`, which marks the code pages of the parcels its `code_hash` covers (`pc..end_pc`). A dropped range is `(pc, last_pc + 3)` and may reach two parcels past the range `enable_uop` marked; without the marking a block there would sit on a page whose writes set no dirty bit and would never be revalidated.
5. Async path: `uop_submit_dropped` sends the merged ranges to the service (ISA-mode code and a full request ring stay with the caller: translated synchronously, respectively queued again), `uop_collect` installs the answers through `uop_install_done`, which recomputes `code_hash` on the live core and does not install a block whose code changed since the request (its range goes back to `dropped`). An empty answer means "not translatable": nothing is installed and nothing is retried. A block whose pc, `end_pc` and hash match a live block is a twin and is skipped. A block that holds the live stop pc as an interior uop (the worker's stop pc is fixed at spawn, and `uop_set_stop_pc` only repairs the blocks that exist when it runs) is not installed either (P7): its exact range `(pc, end_pc)` is translated on the live core with the live stop pc, once for both PEy modes, and nothing is queued, so the same block does not come back from the worker.
6. Known limitation: a range that retranslates to zero blocks leaves no block to drop later, so it stays interpreted until the next `enable_uop`. A dropped range is `last_pc + 3`, up to two parcels past the block, so a block retranslated again and again widens by up to two parcels per round (bounded by `max_block_steps`).

## 6. Cost model and report

`runner/uop_report/model.rs` turns counters into modeled host cycles. `steps_native` is a subset of `steps_uop` (native blocks are one kind of uop step; `UopStats` is frozen, so the contract is documented in `model.rs` and `tools/uop_gates.py`, which rejects a report with `steps_native > steps_uop`). All costs are ASSUMED until gate K0: dispatch 6, transition 38, `Interp` step 100, Tier 1 work 42 per step, native 38 per step all-in. Reference: ORG Core2, 6,280 steps, 8,478 uops, 520 blocks, 125 `Interp` steps gives about 340k cycles (Tier 1) and about 236k to 246k (Tier 2). Tests pin both totals.

`uop-report` (nord-tools) prints one JSON object, schema 1, hand-written, counts only:

`{"schema":1,"label":s,"window":"measured"|"all","replay":{checked, skipped},"stats":{passes, blocks_run, uops, steps_uop, steps_interp_uop, steps_core_step, steps_native, exits[6], guard_fail[9], smc, translations, poisoned, maintain_calls, shadow_checks, shadow_mismatch, shadow_skipped},"model":{tier1_cycles, tier2_cycles}[,"block_steps":{edges[11], counts[12], entries, steps, chained, empty}]}`

| Member | Meaning |
|---|---|
| `window` | `measured`: the counters are the measured passes only (`uop-report` resets after the warm-up; `lle_sharc_bench` subtracts the snapshot it took when the first measured pass started). `all`: every pass, warm-up included. |
| `replay` | passes of `uop-checked` replayed on the interpreter and found equal (`checked`) and passes it could not replay because the core has peripheral models (`skipped`). Separate from `stats.shadow_checks`, which stays the engine's own count of blocks checked. A run with `skipped > 0` has not shown exactness (`uop-report` exits 3). |
| `block_steps` | block-length histogram of design 11.3, present for `uop-report` only: steps run by each block entry, bucketed by `edges` (inclusive upper bounds; `counts` has one more, open bucket). `entries` are bucketed entries, `chained` entries that ran 2 or more linked blocks, `empty` entries that bailed before a step. `entries + empty + 2 * chained <= blocks_run`, equal when nothing chained. Edges are ASSUMED. A static table of the translated blocks needs a read-only accessor on `core::uop` (see the work package notes). |

`uop-report` runs `warmup + passes` passes on one thread (it can reset the counters between the phases); `lle_sharc_bench --uop-report FILE` runs the cores on their own threads and reports counters minus the warm-up snapshot. The report has no `block_steps` and no `replay` there.

`uop-report --profile [--profile-rows N]` (default 24 rows) wraps the handler table for the measured passes and prints, on stderr, the tables of section 11.1; the JSON is the same with and without it.

The default binary arms the engine on a synthetic poll program (no firmware) and is the schema and wiring check; with firmware (`--image`, `--preset`) the same report comes from the real pass of that core.

## 7. Gates (`tools/uop_gates.py`)

Reads the report JSON only; exit 0 pass, 1 fail, 2 bad input. All thresholds are ASSUMED decision thresholds.

| Gate | Condition |
|---|---|
| G2 | uops per step <= 1.35; `Interp` plus `Core::step` steps <= 6% of steps (fast share >= 90%); `Slow` exits <= 20 per pass; `maintain_calls == 0` and `smc == 0` in steady passes (evaluated only on a report whose `window` is `measured` or absent; a `window: "all"` report fails both, as the warm-up is where translations and revalidations are expected) |
| K3 | modeled Tier 2 cycles per pass <= 290,000 (1.4 x 207,360) |

The other gates of design section 12 need wall-clock or firmware runs and are evaluated by their owners (G1 by `verify/`, G3 and K4 by the A/B driver).

## 8. Verification (`verify/`)

| Module | What it checks |
|---|---|
| `compare` | `exact_diff(a, b) -> Option<ExactDiff>` over `FIELDS`; a perturbation test changes each field and demands a diff |
| `snap` | `CoreSnap::capture/restore` (registers and sequencer, not SRAM or peripherals); round trip identity |
| `gen` | deterministic xorshift64* `Rng`, edge words, `fill_state`, `random_program_from(rng, pool, n)` (each family brings its own table; `PROGRAM_POOL` and `random_program` stay the shared default), `core_with_code` |
| `mutate` | 10 mutant classes wrapped around handlers through a thread-local inner table; each must change the diff |
| `fuzz` | `diff_program_run` returns a `DiffRun` (diff, build report, stats) whose `exercised()` is true only when something lowered to a fast uop and ran; `diff_program`, `fuzz` wrap it; iterations from `NORD_UOP_FUZZ_N` (default 100, release gate 200,000 blocks per family). A test that never reaches `exercised()` is vacuous |
| `count_alloc` | test-only: the one `#[global_allocator]` of the lib test binary and `allocs_in(f)` (per-thread count) for the no-allocation assertions |
| `census` | replays the committed hardware-measured single-instruction cases under `Engine::Uop` and `UopChecked` |
| `shadow` | `shadow_run_with`: engine result and interpreter result compared, interpreter result wins |
| `tv` | translation validation on random states through the shadow check |
| `sweep` | exit sweep: every uop boundary of a block is a valid exit |
| `lockstep` | `lockstep_cores` (any two cores), `lockstep_pass` (one pass: the interpreter decides where it ends, the engine runs the same steps through `run_uop`, full strict state compared every chunk), `firmware_lockstep` (below) |
| `lockstep_fw` | `firmware_lockstep(chunk)`: boots the user's ORG Core2 and PNO Core2 images from the directory in `NORD_UOP_FW` (`ORG/core2_sram.bin`, `PNO/core2_sram.bin`, the `nord-lle` layout, made by `tools/ns4_dsp_ldr.py IMG --sram`), 4 passes each (ORG with the eight-voice load of `uop_report::measure::real_org`), `Skipped(why)` naming the missing variable or file, `Failure::{Diff, Setup}` otherwise |
| `fuzz/` (test-only) | the long differential fuzz, see the table in `fuzz/mod.rs`; knobs `NS4_FUZZ_CASES`, `NS4_FUZZ_SEED` |

Fuzz checks that every claim of "green" rests on (each has a wrong handler, a doctored input or a deliberately broken variant that it must reject):

| Check | What it requires | Fails on |
|---|---|---|
| exercised | every case ran a fast uop (`Ran::exercised`); at most `max(2, 1 in 50)` non-heavy cases vacuous per sweep, at least 55 percent of the heavy ones (`driver::vacuity`) | a generator that lets 1 in 10 (or 1 in 20 from 100 cases) end vacuous |
| per-kind census | every registered uop kind ran at least once over the battery of `fuzz/coverage.rs` (`kinds::unexercised`); `NOP` and `FIN` are excused: no production lowering emits them | a sweep of one family leaves the kinds of the others unexercised (negative control) |
| integer edges | `Prep::int_edges` puts `INT_EDGES` (saturation and wrap boundaries, ties, 16-bit boundaries) into the data registers of both elements and sets ALUSAT by a coin; programs hold the kinds the edges matter for (`Pools::by_kind`); the clean sweep reaches an ALUSAT saturation, an ALU wrap and an MR spill out of the 64-bit window in at least 5 percent of its cases each (`Edge`); the directed sweep of `fuzz/coverage.rs` adds edge cases for every fixed-point kind | the seeded bugs of `fuzz/seeded.rs` (below) |
| exit sweeps | every split of every shape (straight, branching, loops, interrupts armed), `split_sweep`; plans cut into slices of 1 to 6 steps (`inject::random_plan`) | the planted wrong handlers of `Mutant` through both |
| events | latched interrupts, `IRPTL` and `IMASK` writes, restarted timers and scheduled interrupts at random step boundaries; a timer that expires inside one long slice | an event applied to one core only |
| after an interrupt | at least 25 percent of the cases that served their first interrupt entered a block afterwards (`events::resumed_enough`) | an engine that refuses every block after the first interrupt (the old `Window` row) |
| firmware | the lockstep of `lockstep_fw` on the real passes | a planted wrong handler in the real engine core |

Fuzz findings, both resolved. 1: `irq_due` differed after a run that ended in a fault (a defect of `shadow_run`, section 4a). 2: blocks refused for good after the first interrupt (the `Window` row, section 4). `NS4_FUZZ_STRICT` is gone: both tests assert the resolved behaviour.

## 9. Work packages and ownership

Each stub file starts with `OWNER: <package>`; after W0 a file belongs to one package. `types.rs`, `config.rs`, `run.rs`, `hot.rs`, the top `mod.rs` and existing files change only by amendment; a directory `mod.rs` belongs to the package its header names. The full table (files, interfaces, acceptance) and the protocols P1 to P14 are in design section 11. Waves are merge waves.

| Wave | Packages |
|---|---|
| 1 (independent, parallel worktrees) | W1-VERIFY, W1-KERN, W1-LOWER, W1-SVC, W1-RUN (also owns the gate evaluator and the `lle_sharc_bench` wiring), W2-DRIVE, W2-FLOAT, W2-FIXED, W2-MOVE, W2-FLOW |
| 2 | W3-FUZZ, W4-NCORE (feature `uop-native`) |
| 3 | W4-NSVC, W5-NFLOAT, W5-NMOVE |
| 4 | W6-NREG (only if K6), W3-DOC |

## 9a. Handler and service details (wave 2)

- Handler ABI: `handler(ctx, up)` gets `up = uops.as_ptr().add(i)`, a pointer into the block slice, never one made from a `&Uop` (that covers one element). The float family relies on it: after a raised arithmetic exception `run.rs::poked` returns `Jump` to the next uop's pc (`(*up.add(1)).pc`) unless `irq.due` is unchanged or the uop is `UF_LAST`/`UF_FIN`, so the interpreter prologue sees the interrupt at the step where it would have.
- Kind tables and operand layouts are in the module docs of `exec/h_float/mod.rs` (FGEN..FABSNEG), `exec/h_fixed/kinds.rs`, `exec/h_move/layout.rs` (register classes split at `SYS_UREG`, the same constant as `lower::cut::SYS_UREG`) and `exec/h_flow/mod.rs`. Each float kind carries a `VERIFIED` tag naming its differential test.
- Moves with a compute (`exec/h_move/fused.rs`, kinds `0x340..0x35F`, `0x360`, `0x361`): types 3a, 4a and 5a with a compute field are ONE uop that carries the move's operands (the plain kind's layout) plus the handler kind and operand of the compute, which `FloatFamily` or `FixedFamily` lowered for it as an instruction of its own (`lower/moves/form.rs::fuse`). The handler runs, in the interpreter's order: address, plain-access check, capture of the stored registers, the compute through the handler table, the access, broadcast, index update. Everything that can bail happens before anything is written (the access must be plain, the compute handler answers `Slow` with the core untouched), so a `Slow` leaves the core as `Core::step` expects it. The compute handlers are called through the published copy, not through the table of the running engine, so a mutant of `verify/mutate.rs` that replaces a float or fixed handler in the engine's table does not reach the compute inside a fused uop; the compute's own differential tests (`h_float/diff.rs`, `h_fixed/diff*.rs`) and `diff_fused.rs` (which compares the whole fused uop with `Core::step`) cover it. A compute that raised an arithmetic exception pokes `irq.due`: like the float handlers the uop then returns `Jump` to the next uop's pc unless it is `UF_LAST` or `UF_FIN`. A fused form in the first delay slot of a delayed branch stays `Interp` (same rule as the float family). The compute table is a copy published by `UopHot::handler_table` (`h_move::publish`), so no handler allocates. VERIFIED by `exec/h_move/diff_fused.rs`.
- Conditional transfers (`exec/h_move/cond.rs`, kinds `0x380..0x39D`): types 3 and 4 with `IF cond` and no compute are the plain transfer behind the interpreter's per-element conditions (x for PEx, y for PEy in a PEy block; a register that is not a data register loads when either holds; the index updates when either does; nothing at all when neither does). Operand `b` holds the condition in bits 0..4 and the type 4 immediate in bits 26..31. VERIFIED by `exec/h_move/diff_cond.rs`.
- DO_UNTIL (arithmetic loops): `Core::refresh_check` computes the check address with two walks (`walk_body`) and does not allocate; `the_check_address_equals_the_list_walk_on_random_bodies_and_does_not_allocate` compares it with the list walk on 400 random bodies, and `h_flow/allocs.rs` counts 0 allocations for a steady call of every flow handler, DO_UNTIL included.
- `TransReq::capture` copies `lo..hi` plus `TAIL_WORDS` (8) of the code window; it returns `None` for an empty range, a range over `CODE_SPAN`, or ISA-mode code. The service (`Service::new/spawn/spawn_with/submit/poll/pump`) has a request ring of `CAP = 16`.
- `exact_diff` hidden extension: the f40 registers compare `effective_f40` (`lo` counts only while `tag == r`) plus `raw_ext` (`lo`, and `tag` if `lo != 0`), so a stale `lo` under a different tag is seen when it can matter.
- Revalidation keeps a block whose `code_hash` is unchanged (P6); a dirty bit walks exactly the 64 pages of its bitmap word (`PAGES_PER_WORD == u64::BITS`, test `a_dirty_bit_walks_exactly_the_64_pages_of_its_bitmap_word`).

## 10. Provenance and open items

- Constants in the cost model, the page size (256 short words), the 8 translation-validation states and every gate threshold are `ASSUMED`; nothing here is `VERIFIED` against hardware beyond the layout tests (`uop_is_16_bytes`, `code_pages_cover_short_window`, handler-table order, `CTX_*` offsets).
- Sticky bail of the fixed uops (`exec/h_fixed/mod.rs`, measured by `h_fixed/diff_sticky.rs`): a fixed uop whose effect sets an arithmetic sticky bit answers `Slow` (the uop did not run) and the interpreter runs it. Latching is not a no-op even when STKY already holds the bit: `note_arith_exception_in` re-raises the vector and pokes `irq.due` to 0 on every event (PRM A-21), which `exact_diff` compares. Share of bails: 3 of 480 cases (0.6%) on the census pool (T2a, T2b, T6n; 2 seeds, both PEy modes), 24 of 840 (2.9%) on edge-biased random ALU programs (an upper bound: the rig draws operands from the edges). The handler is kept as is. On the real passes it never fires: 0 `Slow` exits per pass on ORG Core2 and PNO Core2 in all three measured states (section 11.3).
- `AF` (all-float flag) in `h_fixed/eff.rs`: the position and "float sets it" are `VERIFIED` (`simd_measured.rs`); "a fixed ALU op clears it" is `ASSUMED` (an ASTAT measurement after a fixed op that follows a float op would confirm it).
- Tier 2 (`core/uop/native/`) is section 12. `Engine::UopNative` still arms Tier 1 only until `arm_for` calls `Core::uop_native_install` (the one-line wiring that `runner/` owns, see 12.5).
- Real-time on ORG Core2 stays unlikely (design 9.2: x1.14 raw); the hybrid verdict in `sharc-lle-realtime.md` stands until K3 passes.
- Registered kinds that production never emits: `NOP` (0x000, only the test lowerings `harness::flow_only` and `support::fast_lower` build one; `lower_insn` makes an unclaimed instruction an `INTERP` uop, a `NOP` instruction included) and `FIN` (0x002, the translator sets `UF_FIN` on the uop instead). Their handlers run only in their own unit tests. `fuzz/coverage.rs` excuses them by name and fails when an excused kind runs, so the list cannot go stale. Decision left to the owner: delete the two kinds or give them a use.
- Observation (not verified further): vacuous fuzz cases cluster on the `Loop` guard row. A case whose first block bailed and that then entered a `DO` loop through `Core::step` was refused every later block (100+ `guard_fail[Loop]` in one 171-step run) and ran entirely in the interpreter. Exact, so not a divergence; it costs speed only on that shape. `fuzz/driver.rs` tolerates it (`SMALL_SWEEP`).
- The engine never produces a saturated or wrapped fixed-point value or a multiplier overflow: a uop whose effect sets an arithmetic sticky bit returns `Slow` before it writes (`exec/h_fixed/run.rs`), and `Core::step` does the arithmetic. A wrong saturation constant in `exec/h_fixed/alu.rs::limited` is therefore dead in the engine and only the `h_fixed` unit tests (`run::forced`, the handler without the bail) can see it; no engine-level harness can, by construction. What the fuzz can see at the edges is the decision around them, and `fuzz/seeded.rs` seeds exactly that: `NegativeSaturation` (the bail missing on a negative overflow with ALUSAT, constant `0x8000_0001`), `HalfUp` (the average rounds a tie up) and `MrTruncated` (the multiplier without its bail, MR cut to 64 bits). EMPIRICAL, 60 cases each with the float-edge generators of the plain fixed-point sweep: `NegativeSaturation` found in 2, `HalfUp` in 0, `MrTruncated` in 32 (the bail is removed on every overflow, so any spill shows); the integer-edge sweep finds each within its first two cases, the focused directed sweep within 64 attempts.

## 11. Performance of Tier 1 (host work per pass)

Question of the perf work: how much host work does one pass cost, where does it go, and what removes it without changing one bit of the state. The unit is **host instructions per pass** (`Ir`, counted by `valgrind --tool=callgrind`), plus the engine's own counters, so the numbers do not depend on the host's load. Wall-clock is given once, as median of 9 runs with min and max, and is not a verdict.

### 11.1 Method

| Item | How |
|---|---|
| Firmware | OS v1.68 downloaded into the git-ignored `.reference/`, container cut from the `.exe`, `ns4 inspect --unpack`, `tools/ns4_dsp_images.py` and `tools/ns4_dsp_ldr.py --sram` for the SRAM images of ORG Core2 and PNO Core2 (`target/`, never committed). ORG Core2 gets the 912 ARM messages of `docs/research/data/org-system-load-core2.script` flattened to pass 0 plus `DM(0x3e021) = 1`. Tests do not need any of it. |
| Run | `uop-report --ranges probe --image IMG --preset org [--msgs FILE] --warmup 16 --passes N`: only code the passes run is translated (`smc` 0, `maintain_calls` 0). |
| Host instructions per pass | Run twice, once with `--passes 20` and once with `--passes 120`: `valgrind --tool=callgrind --callgrind-out-file=/dev/null --toggle-collect='nord_sharc::runner::uop_report::measure::measure*' target/release/uop-report --ranges probe --image target/sram/ORG/core2_sram.bin --preset org --msgs ORG2.script --warmup 16 --passes N`. The `--toggle-collect` counts only the measuring loop (`measure_profiled` and what it calls); the `Collected : Ir` line of stderr is the total. Host instructions per pass = (Ir with 120 passes - Ir with 20 passes) / 100: the boot, the probe and the arming cancel. Two runs give the same number to the unit. `ORG2.script` is `docs/research/data/org-system-load-core2.script` followed by the line `0 0x3e021 0x1`; PNO Core2 takes no `--msgs`, `--preset org` for both Core2 images (PNO Core1: `--preset pno --msgs docs/research/data/org-system-load-pno1.script`; FX Core2: `--preset fx2`). |
| Dispatch profile | `uop-report --profile`: the handler table is wrapped for the measured passes (`exec/profile`), so the tables below are exact dispatch counts, not samples. |
| Exactness | every round: `cargo test -p nord-sharc --all-features` (the fuzz, verify, census and exit-sweep suites included), and `uop-report --engine uop-checked`, which replays every pass on the interpreter and compares all state: 200 passes of ORG Core2 and of PNO Core2 compared, 0 differences, 0 not comparable, with the ranges of `probe` and with `extent`. |

### 11.2 Counters, before and after

Base is the engine of PR #708. ORG Core2 runs 6,280 steps per pass, PNO Core2 4,266. `uops` are dispatches, `INTERP` the steps run through `exec_cached`, `Core::step` the steps the driver left to the interpreter (the guard row `Steps`: the deadline falls on a block entry, 14 per pass, unchanged).

| Core | Round | Host instr/pass | vs previous | `INTERP` steps/pass | uops/pass | blocks/pass | `Slow` exits/pass | `Core::step` steps/pass |
|---|---|---:|---:|---:|---:|---:|---:|---:|
| ORG Core2 | base | 4,268,255 | | 2,731.8 (43.6%) | 6,265.6 | 229.6 | 0 | 14.0 |
| ORG Core2 | 1 fused move+compute | 2,538,023 | -40.5% | 439.3 (7.0%) | 6,265.6 | 229.6 | 0 | 14.0 |
| ORG Core2 | 2 conditional transfers | 2,462,812 | -3.0% | 268.4 (4.3%) | 6,265.6 | 229.6 | 0 | 14.0 |
| ORG Core2 | 3 dispatch fast path | 2,444,656 | -0.7% | 268.4 (4.3%) | 6,265.6 | 229.6 | 0 | 14.0 |
| ORG Core2 | 3b compute table published (no allocation in a handler) | 2,440,015 | -0.2% | 268.4 (4.3%) | 6,265.6 | 229.6 | 0 | 14.0 |
| PNO Core2 | base | 2,740,253 | | 1,933.0 (45.5%) | 4,252.0 | 199.0 | 0 | 14.0 |
| PNO Core2 | 1 | 1,569,929 | -42.7% | 436.0 (10.3%) | 4,252.0 | 199.0 | 0 | 14.0 |
| PNO Core2 | 2 | 1,495,577 | -4.7% | 266.0 (6.3%) | 4,252.0 | 199.0 | 0 | 14.0 |
| PNO Core2 | 3 | 1,482,914 | -0.8% | 266.0 (6.3%) | 4,252.0 | 199.0 | 0 | 14.0 |
| PNO Core2 | 3b | 1,480,044 | -0.2% | 266.0 (6.3%) | 4,252.0 | 199.0 | 0 | 14.0 |
| synthetic poll (11 steps) | base, 1, 2 | 7,351 | | 10 | 11 | 2 | 0 | 0 |
| synthetic poll | 3 | 7,321 | -0.4% | 10 | 11 | 2 | 0 | 0 |

Total (head of the branch, round 3b): ORG Core2 -42.8%, PNO Core2 -46.0%. The host instruction count per pass is the deterministic counter; the uop and block counts do not move because a fused uop is still one uop for one step. Gates (`tools/uop_gates.py`, thresholds ASSUMED): G2 on ORG Core2 went from 4 failing rows (fast share 56.3% against 90%, `INTERP` share 43.7% against 6%) to passing (fast share 95.5%, 4.5%); PNO Core2 passes all rows but the `INTERP` share (6.56% against 6%: the remaining long-word moves and NOPs, 11.3.3). K3 (modeled cycles, ASSUMED constants that do not know the fused kinds) still fails on ORG Core2 (326,441 against 290,000) and now passes on PNO Core2 (228,486): the model is not a measurement and this PR does not change it.

Wall-clock, not a verdict (shared cloud host, load average 1.5 to 2, `lle_sharc_bench --core ORGc2=... --engine uop --uop-ranges probe`, mean microseconds per pass of 300 passes, 9 alternating runs): base median 302.4 us (min 265.3, max 422.1), after round 3 (7aec818) median 144.1 us (min 139.2, max 231.3), the same direction as the counter.

### 11.3 What the profile showed

**11.3.1 Where the host work was.** ORG Core2 base (callgrind inclusive cost of the 136 passes of the measuring loop, 530 M instructions): `dispatch::run` 97.2%, of which `interp_handler` 401 M (75.7% of the pass, 78% of the dispatch) for 43.6% of the steps: one `INTERP` step cost about 1,080 host instructions, a fast uop about 240 (float kernels included). Handlers by dispatch count, per pass: `INTERP` 2,731.8 (43.6%), `XFER+0x9` (load, pre-modify with an immediate, R) 741.8 (11.8%), `XFER+0xe` 280.2, `XFER+0xc` 247.9, `FGEN` 223.5, `FADD` 219.6, `FMUL` 192.7, `LOAD_IMM+0x2` 186.0.

**11.3.2 What was interpreted, before.** Per pass on ORG Core2: type 4a moves with a compute 1,506.5 (55.1% of the interpreted steps, 24% of all steps), type 3a with a float ALU or multiplier compute 354.5, type 4b conditional 170.9, type 5a register moves and swaps with a compute 416, long-word direct loads 71.7, NOPs 60.2, conditional type 3b 48.0. About 85% of it was a move with a compute in parallel, which the move family declined until the compute families could run next to a move (round 1).

**11.3.3 What is still interpreted.** ORG Core2, 268.4 steps per pass: long-word moves (types 14a 71.7, 3b 48.0 and 15b 15.7: 135.4), NOPs 60.2, type 4a with a condition and a compute 45.9, type 18a bit operations 11.0, a type 5b read of a system register 14.6, one type 5a 1.0. An `INTERP` step still costs about 576 host instructions (`interp_handler` inclusive cost after round 1). A NOP uop was written and dropped: `core/uop/fuzz` and `core/uop/verify` use a NOP program as "the program that lowers nothing" (three `should_panic` and exercised-ness tests that this work may not edit), so lowering NOP is a change for their owner (about -1.3% of the pass: 60 steps at 576 against about 20). The long-word forms would be about -1.9% (135 steps at 576 against about 240).

**11.3.4 Bail-outs.** None on the real passes of ORG Core2 and PNO Core2 (the other cores are in 11.3.5a): the block exits over 300 passes are 38,288 `Ok` and 30,600 `Jump` (102 `Jump`s per pass: 41 returned by the `RET`, `JUMP_I` and `JUMP` handlers, 32.0, 6.0 and 3.0, the others by the dispatch loop after the `finish_step` of a delay slot), `Fault`, `Guard`, `Smc` and `Slow` are 0, so the fixed-sticky bail (0.6% of census cases, 2.9% of random ALU) costs nothing here and was not worked on. The 14 `Core::step` steps per pass are the `Steps` guard row (a deadline at a block entry) and are 0.2% of the steps. The fused handler bails only before it writes: a non-plain access or a compute that asks for the interpreter answers `Slow` with the core untouched.

**11.3.5 Steps per block.** `blocks_run` is 229.6 per pass at 27.3 steps. The driver chains linked blocks inside one `uop_try`: 14 entries per pass (1 plain, 13 chained), each ending where a deadline falls on a block entry and one `Core::step` runs, so the entry histogram of section 6 has one bucket. Runs between two exits (`--profile`, fall-through blocks of the size cut merge): 41 per pass, 36.6% of 9 to 16 steps, 14.6% of 17 to 32, 39.6% of 129 to 256, 7.3% of more.

**11.3.5a Other cores.** Measured the same way (`--ranges probe`, 16 warm-up passes, 100 or 200 measured), counters only, base against head. The `Slow` exits are the fused uops that asked for the interpreter before writing (a non-plain access or a compute that sets a sticky bit), exact and counted once each.

| Core | Host instr/pass base | head | `INTERP` steps/pass base | head | `Slow` exits/pass base | head |
|---|---:|---:|---:|---:|---:|---:|
| FX Core2 (`fx2`, 3,220 steps) | 1,863,519 | 1,317,024 (-29.3%) | 1,287.0 (40.0%) | 452.0 (14.0%) | 0 | 4.0 |
| PNO Core1 (`pno`, 7,890 steps, 7,340 load messages) | 8,462,267 | 6,880,575 (-18.7%) | 4,466.6 (56.6%) | 1,735.1 (22.0%) | 137.9 | 254.4 |

PNO Core1 gains less: 1,420 of its 1,735 remaining `INTERP` steps are type 1a dual data moves with a compute (`DualMove` with a multifunction, float ALU, shifter or multiplier compute: 1,208, 74, 74 and 64 per pass), a fused form this work did not make, and about 225 `Slow` exits per pass come from the fused loads `XFER_C+0x6` (101) and `XFER_C+0x3` (93) and the fused register move (30): each costs the `Slow` exit and one `Core::step`, which is what the interpreted step cost before. A dual move with a compute is the next candidate for a PNO Core1 round; handling a non-plain access inside the fused handler (after the compute, through the slow path of `Mem`) would remove the `Slow` exits, but then a fault after the compute could not be replayed (`Core::step` would run the compute twice), so it needs a stored fault first.

Limits: FX Core1 (`fx1`) and the PNO Core1 preset without messages do not return to their poll loop under `uop-report` in the base either (exit 3: the `fx1` preset needs `FxPeer::before_pass`, the Core1 hand-over counter, driven by the scheduler of `lle_sharc_bench`, which `uop-report` does not run), so they have no counters here. SY1SY2 and SMP have no SRAM image: `tools/ns4_dsp_ldr.py` finds no loader stream in `dsp_image_3_SY1SY2.bin` and `dsp_image_4_SMP.bin` (`not a loader stream (parsed 0 blocks)`), and their presets (`sy`, `smp`) need one. ORG Core1 was not measured.

**11.3.6 What was not done, and why.**

| Candidate | Why not |
|---|---|
| Superinstructions for adjacent pairs | The dispatch loop is about 34 host instructions per uop (10.6% of the pass); fusing the most frequent pair (`XFER+0x9` twice, 5.0% of pairs) saves about 25 instructions on 310 pairs per pass: 0.3%. The loop was trimmed instead (round 3). |
| Cheaper entry guards, block chaining on `Jump` | `guard::check` is 1.1% and `uop_enter` 1.2% of the pass; the links are already cached (`next_block`), 14 entries per pass. Below 5% even if free. |
| The float next-uop pointer | Read only after an arithmetic exception (cold); no cost in a steady pass. |
| Handler table lookup without bounds check | Measured: no change in the counter (2,444,658 against 2,444,469). Reverted. |
| Zero allocation in the dispatch loop | Already the rule; the fused handlers needed a table the first call would have built, so it is published when the engine's table is built (`h_move::publish`), and `a_fused_uop_allocates_nothing_not_even_on_its_first_call` pins it. |

### 11.4 Stop rule

Round 2 gained 3.0% (ORG Core2) and 4.7% (PNO Core2), round 3 0.7% and 0.8%: two consecutive rounds under 5% in the deterministic counter, so the work stops here. Where the host work of a pass is now (ORG Core2 after round 3, self cost of the measuring loop grouped by symbol name): float handlers and kernels 47.8% (exact 40-bit arithmetic), move handlers 18.8%, dispatch loop 10.8%, the interpreter (`INTERP` uops and the 14 `Core::step` steps) 9.7%, fixed handlers 5.6%, the entry guard, driver and the rest about 7%. None of the remaining candidates of 11.3.3 and 11.3.6 reaches 5% alone. A further step needs either Tier 2 or a cheaper exact float kernel, not more Tier 1 handlers.

Provenance: the instruction counts are measured (callgrind 3.22, x86-64, rustc 1.100.0, release profile of the workspace, ORG/PNO images of OS v1.68) and reproducible to the unit; the 5% threshold and the round boundaries are the task's, ASSUMED; the 11.3.6 estimates of 0.3% and 1.3% are arithmetic on the profile, not measurements.

## 12. Native tier (Tier 2, feature `uop-native`, bean `ns4-nat1`)

Code: `crates/nord-sharc/src/core/uop/native/`. Off by default (`UopConfig::native`); the default build does not compile it. A block runs natively only when its `Block::native` slot holds an entry; every other block, and every uop an emitter declines, runs as in Tier 1.

### 12.1 Which families are native

Before this change: none. `enter` answered `Slow`, every emitter declined, no block had a slot. Now (`UopConfig::families` bits `FAM_FIXED = 32`, `FAM_MOVE = 4`, `FAM_FLOW = 8`; `FAM_FLOAT = 2` and `FAM_REGPROMO = 16` are unchanged stubs; bit 1 is call-threaded and is always on):

| Family | Uop kinds | Native | When it calls the handler instead |
|---|---|---|---|
| Core | `NOP` | inline (nothing); the lowering turns the instruction NOP into an `INTERP` uop today, so this kind is not reached from firmware code | never |
| Core | `INTERP`, `FIN`, `BAIL` | call | always |
| Fixed | ALU `0x01 0x02 0x05 0x06 0x0A 0x0B 0x21 0x22 0x25 0x26 0x29 0x2A 0x40 0x41 0x42 0x43 0x61 0x62`, PEx and PEy (`UF_SIMD`), conditions EQ LT LE AC AV MV MS SV SZ TF and their negations (`inline_fixed.rs`, `cond.rs`) | inline | an element whose condition holds overflows (AV): the handler answers `Slow` (sticky bail), as before |
| Fixed | ALU `0x09` avg, `0x30` abs, `0x63` clip, multiplier, shifter, dual, multifunction; conditions FLAG pins, SF, NOT LCE | call | always |
| Float | all | call | always (`FAM_FLOAT` not built) |
| Move | `LOAD_IMM` R and S classes, `MODIFY` (linear buffer), `MODIFY_IMM` (linear), `BITREV_IMM` | inline | `MODIFY`: `L[Is] != 0` |
| Move | transfers R and S classes, 5 address modes, load and store, PEx and PEy | inline, guarded | address outside the SRAM window (also `addr + 1` in SIMD), `I0`/`I8` bit-reversed, circular post-modify (`CBUFEN` and `L != 0`), a load with `rwatch_on`, a store to a watched address, with a JIT engine, inside the decode-cache extent, on a marked code page or with `RF_SMC` set |
| Move | broadcast loads of `I1`/`I9`, OTHER register class, `IMM_STORE`, `REG_MOVE`, `REG_SWAP`, `DUAL` | call | always |
| Flow | `JUMP`, not a call, not delayed, conditions as above | inline, guarded | a loop frame or a delayed branch is active (`native_quiet` false) |
| Flow | calls, delayed jumps, `JUMP_I`, `RET`, `DO_COUNT`, `DO_UNTIL`, `IDLE`, `SYS_LOAD` | call | always |

The tail of a `UF_FIN`/`UF_CB` uop (loop back-edge, delay-slot countdown, wrap latch) is `native_after`, a Rust function with the decode lookup replaced by the next pc and the loop kind read once at install. It is not inline: the loop and call stacks are `Vec`s.

### 12.2 Block function and exit protocol

One function per block, `fn(*mut NativeCtx, *const Uop) -> u32`, the dispatch loop of `exec/dispatch.rs` unrolled. `NativeCtx` is `repr(C)` with the `UopCtx` first, so the same pointer is the context of every handler call. Constants known at install (`ctx.done` before each call, the exit `done`, handler addresses) are immediates; `block.steps` and `cum` must agree with the sum of the uop steps or the block is refused.

| Result of a uop | Exit of the function | Materialized by `enter` |
|---|---|---|
| `Ok` | continue; at the end `Ok`, index `n` | `pc = end_pc`, `steps = base + done` |
| `Jump` | `Jump`, `done` includes the uop; `UF_FIN`/`UF_CB` skipped | `pc = ctx.next_pc` |
| `Smc` | `Smc`, `done` includes the uop; the tail runs, a `finish_step` that moved the pc wins (`Jump`) | `pc =` next uop's pc, `end_pc` after the last |
| `Fault`, `Guard`, any other code | the uop did not run, `done` before it; unknown codes are `Slow` | `pc = u.pc` |
| `Slow` | as `Fault` | `pc = u.pc` |
| room lowered by a call or `native_after` below `block.steps`, before the last uop | `DEOPT` (6): the rest of the block runs in `exec::run_block_checked` from the next uop with `room - done` | as Tier 1 from there |

`enter` sends a block to Tier 1 without running generated code when the slot is empty or its identity (`pc`, `len`, `code_hash`) no longer matches the block, and to the checked loop when `room < block.steps`; both are counted as `declined`.

### 12.3 Verification

| Check | Where | What a failure looks like |
|---|---|---|
| Exit protocol: every placement of `Ok Jump Fault Guard Smc Slow` and two room-lowering handlers at every uop of blocks of 1 to 5 uops, with `UF_FIN`, `UF_CB`, an active loop, rooms 0 to `n + 3`: result, uops run, `pc`, `steps`, `irq.due`, loop stack equal to `exec::run_block` | `native/diff_exits.rs` | `every_exit_placement_equals_the_dispatch_loop` |
| Fixed ALU: each listed opcode on random states with the hidden state filled (sticky, ASTAT extras, stale float extensions, ALUSAT, shifter FIFO), PEy on and off, TRUE, unconditional and random condition codes, slices of 1 to 4 steps (budget expiries inside blocks): `exact_diff` of interpreter, Tier 1 and native after every slice | `native/diff_fixed.rs` | `native differs from the interpreter` |
| Moves: census instructions of every transfer kind on states that place the indices inside the SRAM window, on its edges, in translated code, in the IOP and device ranges, bit-reversed and circular, with watches | `native/diff_move.rs` | as above, plus the watch logs |
| Flow and events: conditional jumps over ALU instructions, in loops, delayed; interrupts at random cycles; a stop pc on an instruction boundary; interrupts and stop pc together | `native/diff_flow.rs`, `native/diff_events.rs` | as above |
| Directed guards: the PEy word at `addr + 1` at the window edges, a watched twin word, a store on a marked page beyond the decoded code, a store into code only the interpreter ran, `RF_SMC` already set, `MODIFY`/`MODIFY_IMM`/`BITREV_IMM` with a live circular buffer (the census holds none: encoded from the field layout), `LT`/`LE` over every AF and ALUSAT combination; the store guard against `exec::mem::wr_plain` at all 4,096 code pages | `native/diff_guards.rs` | as above |
| Engine state: Tier 1 and native `UopStats` (all counters but `steps_native`), `uop_run.flags` and `dirty` equal after every slice | `native/diff.rs` | a dropped guard that leaves the registers alone (an unreported store into code) |
| Mutants (`native/mutant.rs`): 23 planted faults, each must be caught | `diff_fixed`, `diff_move`, `diff_flow`, `diff_exits`, `diff_guards` | a mutant that survives fails its test |

The generators and the comparator are `verify::gen` and `verify::compare` used read-only (the `fuzz/` directory is private to its owner). Cases per test come from `NORD_UOP_FUZZ_N`, capped. A test build compiles with Cranelift `opt_level = none` to keep hundreds of compiles cheap; `NORD_UOP_NATIVE_OPT=speed` runs the same suite on the optimized code, as the release build does.

Mutants and the check that catches each: `AluCarry`, `AluKeepsAf`, `AluNoFxClear`, `AluSkipsBail` (`diff_fixed`: flags, ASTAT, float extension, sticky bail); `LoadWrongTwin`, `StoreSkipsCodeGuard`, `StoreSkipsWatch`, `LoadSkipsRwatch`, `PostModifyIgnoresCircular` (`diff_move`: register, code, watch logs, index); `JumpTarget`, `JumpIgnoresLoop`, `CondInverted` (`diff_flow`); `DoneOffByOne`, `SkipRoomCheck` (`diff_exits`); `ModifyIgnoresCircular`, `SimdTwinWindowLoose`, `SimdStoreTwinUnchecked`, `StoreSkipsNwRange`, `StoreNwRangeLoOpen`, `StoreNwRangeHiOpen` (the last two in `diff_consts`: the guard compiled alone at both ends of the extent), `StoreSkipsPageBit`, `StoreSkipsSmcFlag`, `LeIgnoresAlusat` (`diff_guards`; the first two memory mutants clamp their pointer into the image so the mutant itself stays memory safe).

### 12.4 Counters

Deterministic only: dispatch counts from `NativeStats` (`Core::uop_native_stats`) and host instructions (`Ir`) from `valgrind --tool=callgrind` on a release build of the lib test binary, `NORD_UOP_NATIVE_OPT=speed` (the Cranelift level of a normal build). Per-pass `Ir` is the difference of two runs with 10 and 60 (or 110) passes divided by the difference, so the fixed cost of building the core and compiling the blocks cancels. No wall-clock appears anywhere. Command and workloads: `native/bench.rs` (`NORD_NATIVE_BENCH=<workload>:<mode>:<passes>`; modes `interp`, `tier1`, `native0` call-threaded, `native` inline families). Both workloads are synthetic (no firmware), PEy on, 1,000 steps per pass, small operands so nothing bails; `alu_move` is one 31-step block of 20 moves, 10 fixed ALU ops and a jump back, `flow` is conditional jumps over 2 to 4 ALU instructions (blocks of about 2.7 steps). They show what the families change; they are not the ORG Core2 pass.

Dispatch counts, 60 passes (`attempted` = uops reached by generated code):

| Workload | Mode | Native entries | Uops attempted | Run inline | Tier 1 handler calls | Helper calls |
|---|---|---|---|---|---|---|
| `alu_move` | call-threaded | 1,877 | 58,187 | 0 | 58,187 | 0 |
| `alu_move` | inline families | 1,877 | 58,187 | 56,310 (96.8%) | 1,877 | 1,877 |
| `flow` | call-threaded | 22,351 | 59,889 | 0 | 59,889 | 0 |
| `flow` | inline families | 22,351 | 59,889 | 59,889 (100%) | 0 | 18,771 |

(`declined` entries, 59 and 38, are block entries that did not fit the budget left in the pass and ran the Tier 1 checked loop, not generated code. The one handler call per `alu_move` block is `REG_SWAP`, which stays a call; the helper calls of `flow` are `native_quiet` before each inline jump.)

Host instructions per step (`Ir` per pass / 1,000), by round. Round 1 is call-threaded to inline families; each later round is one change and the percentage is against the round before:

| Round | Change | `alu_move` call-threaded | `alu_move` inline | `flow` call-threaded | `flow` inline |
|---|---|---|---|---|---|
| 0 | `Core::run` (interpreter), reference | 445.3 | | 358.8 | |
| 0 | Tier 1 (`run_uop`), reference | 143.7 | | 336.2 | |
| 1 | inline fixed ALU, moves, jumps (call-threaded base) | 122.0 | 47.5 (-61.1% vs call-threaded) | 358.0 | 232.3 (-35.1%) |
| 2 | SRAM base loaded once per block; entry counters as separate cells | 119.7 | 45.2 (-4.8%) | 331.2 | 205.5 (-11.5%) |
| 3 | guarded inline path skips the result test and room check | 119.8 | 43.8 (-3.1%) | 331.2 | 201.5 (-1.9%) |
| 4 | whole-block runs counted with one add | 118.8 | 42.9 (-2.1%) | 314.2 | 184.6 (-8.4%) |

Reading: on a move heavy block the inline families take 143.7 (Tier 1) and 122.0 (call-threaded) down to 42.9, which is 3.3x and 2.8x fewer host instructions, and 10.4x fewer than the interpreter; the dispatch counts show why (96.8% of the uops no longer call a handler). On short blocks (`flow`) the gain over Tier 1 is 1.8x, because about half of the 184.6 per step is the driver (`Core::uop_enter` with the chain, 48.3k per pass, and `guard::check`, 37.8k, both in files owned by another package) and `enter` itself (41.6k per pass, 112 per block entry); the generated code is the rest, about 57k.

Stop rule: rounds 2 to 4 gave 4.8, 3.1 and 2.1 percent on `alu_move`, so that counter stopped paying after round 2. `flow` gave 11.5, 1.9 and 8.4 percent and did not meet "two rounds under 5%": it was stopped by judgment after round 4. What is left there is the driver, and `enter`'s own bookkeeping (slot and identity lookups with bounds checks, the context setup, the materialization), which would need unchecked indexing to shrink further; that trade was not made.

### 12.5 Wiring, limits and what is not done

| Item | State |
|---|---|
| Install | `Core::enable_uop_native(cfg, ranges)` = `enable_uop` + `uop_native_install`; `uop_native_install` also after `uop_maintain` for the blocks it added (blocks with a slot are skipped). `drive/` and `runner/` are owned by other packages, so `Engine::UopNative` still arms Tier 1 only: the follow-up is one call, `core.uop_native_install()` after `enable_uop` in `runner/uop_pass/engines.rs::arm_for`, and the same in `Core::enable_uop` when `cfg.native` |
| Code memory | owned by the `NativeTable` (`NativeModule`), freed when the engine is disabled or re-armed. A dropped block's function stays allocated until then (one function per translated block; `uop_maintain` retranslation adds new ones) |
| Table | 4,096 slots; a full table leaves the remaining blocks in Tier 1 (`NativeReport::table_full`). Slots are never reclaimed yet (bean `ns4-hpcb`): `NativeTable::tombstone` has no caller and `UopHot::drop_block` leaves `Block::native` set, so after 4,096 translated blocks (counting every retranslation) new blocks stay in Tier 1 (exact, a performance cliff). The wiring package must tombstone the slot where a block is dropped |
| Real time | `uop_native_install` allocates and runs Cranelift. It belongs at arming and at a pass boundary on a non-real-time thread, never inside a real-time pass (`enter` itself allocates nothing) |
| Float, multiplier, shifter, multifunction, `INTERP` | calls of the Tier 1 handlers; no register promotion (`FAM_REGPROMO`) |
| Loop back-edge and delay slots | `native_after` (a call per `UF_FIN` uop), not inline: `Vec` and `Option` have no layout generated code may read |
| Translation worker (`native/service.rs`, `tv.rs`) | skeletons; install is synchronous on the arming thread |
| Hosts | 64-bit little-endian only, enforced by a `compile_error!` in `native/mod.rs` (inline memory bodies read host memory as `u32::from_le_bytes`); x86-64 is what ran here, arm64 is untested; the offsets of `native/ctx.rs` are valid for the build that compiled the crate and are pinned by a test per field |
| Measured on | synthetic workloads only. The ORG Core2 pass needs the user's firmware image (not available here), so K3 stays on the model of section 6 |

### 12.6 Provenance

| Item | Tag |
|---|---|
| Every inline body equals its Tier 1 handler on random states (interpreter, Tier 1 and native compared with `exact_diff` after every slice) | VERIFIED by `native/diff_*.rs`, mutants prove each check can fail |
| Exit protocol equals `exec/dispatch.rs` | VERIFIED by `diff_exits.rs` over every placement (4,000+ cases per run) |
| Cranelift flags (`speed`, no PIC), table size 4,096, the 64-bit and little-endian restriction | ASSUMED (same flags as `core/jit.rs`; 4,096 leaves room over ORG Core2's ~1,000 blocks) |
| Counter workloads (`alu_move`, `flow`) and their mix | ASSUMED: synthetic, move heavy, small values so nothing bails; not the ORG Core2 pass |
| Instruction counts (callgrind `Ir`) | EMPIRICAL: valgrind 3.22 on x86-64, release build, difference of two runs with different pass counts divided by the difference |

### 12.7 Open risk: native code on macOS arm64 (OQ53)

Two macOS arm64 CI runs of PR #723 failed in the native tests, and nothing else did:

| Run, head | Failure |
|---|---|
| 46221899043, `b36860b` | `diff_exits::every_exit_placement_equals_the_dispatch_loop`: a non-zero exit code with `ctx.exit_idx` still `NONE` (`attempt to add with overflow` at `enter.rs:78`) |
| 46226624309, `7203cfc7` | the whole test process died with SIGBUS (a protection fault on macOS) while the native tests ran; no test name, the next test in the log is a different test |

Every exit of a generated function stores `exit_idx` and `done` before it returns (`block_exit.rs`), so the first failure means the function did not run as emitted. The core may already be modified by uops that ran, so no exact way on exists: falling back to Tier 1 from there could diverge silently. `enter` stops (`bad_exit`, a `panic!`) with the block pc, code, index, entry address, thread and whether the bytes in memory equal the emitted bytes (`equals`: the instruction stream was wrong; `DIFFERS`: the memory was overwritten).

| Fact | Source |
|---|---|
| All returns store the index first | `block_exit.rs` (`exit_const`, `exit_dyn`), the only `return_` sites of block functions; `diff_exits.rs` places every exit |
| macOS passed on heads `584ceb1`, `6460cfa`, `88bfc0c`, `6c050f1`, `535e7ed`; failed on `b36860b` and `7203cfc7`. Linux and Windows never failed | PR #723 CI history |
| By default `cranelift-jit` 0.116.1 takes code pages from the global allocator (`alloc::alloc` with page alignment), `mprotect`s them executable, and on `free_memory` makes them writable and hands them back; `pipeline_flush_mt` is a no-op on arm64 outside Linux | crate sources `memory.rs`, `wasmtime-jit-icache-coherence` 29.0.1 |
| The native tests arm thousands of engines, each freed on drop (`jit.rs`), so this path runs thousands of times per process | `diff_*.rs`, `jit.rs` |

**Change (mitigation, cause not proven):** `crates/nord-sharc/Cargo.toml` enables the `selinux-fix` feature of `cranelift-jit`, which gives each module its own anonymous mapping, unmapped on free, so no executable page shares allocator state or comes back from it. It adds `memmap2` 0.2.3 (MIT/Apache-2.0) to `Cargo.lock`. Whether it removes the failures is judged by repeated macOS runs of the same head. Head `1f79a1c3`: macOS green in attempts 1 and 2 of run 46227147931 (8 and 9.5 minutes), against 2 failures in the 7 macOS runs before it; a short streak is evidence, not proof. If a macOS run fails again, the `bad_exit` message or the SIGBUS log is the next lead.

**Fail-loud, one strike.** A run that returns an exit index that is unset or past the block poisons the engine's `NativeTable` (`NativeTable::poison`) and panics (`enter.rs`, `bad_exit`). It is fail-loud, not fail-closed: the panic is the only exact answer for that run, because uops may already have changed the core. A caller that survives the panic (a plugin host, a test harness with `catch_unwind`) gets Tier 1 for every later entry of that engine (`enter` checks `is_poisoned` first, counted in `declined`); the flag is never cleared. Tests: `enter::tests::a_function_that_leaves_the_exit_index_unset_stops_enter`, `an_exit_index_past_the_block_stops_enter`, `after_one_bad_exit_every_entry_runs_tier_1_and_equals_the_dispatch_loop`; each fails with the guard `if (idx as usize) > n` replaced by `if false && ...`.

**Reachability and gate.** `enter` is reachable only with the opt-in cargo feature `uop-native` (`drive/chain.rs` `uop_native`, called from `uop_exec` for a block with a native slot). The tier can be selected (`SharcTier::Native` to `Engine::UopNative` in `nord-lle`, `runner/pass_sched`, `lle_engine_run --sharc-tier uop-native`), but on this commit no code outside `native/` calls `uop_native_install` or `enable_uop_native` (checked with `grep -rn` over `crates/`), so a selected native tier still runs every block in Tier 1 unless a caller installs; tests and `native/bench.rs` do. The `uop-native` feature, `SharcTier::Native` and `Engine::UopNative` must not be enabled by default or recommended, and the install call must not be added to `arm_for`, until both hold: N consecutive green macOS arm64 CI runs of one head (N not below 10) and an arm64 host loop of 30 or more passes of the exit sweep and the native differential tests. The candidate causes the arm64 loop has to separate: icache invalidation after writing code, W^X toggling, slot reuse after `drop_block`, an arm64 lowering fault.
