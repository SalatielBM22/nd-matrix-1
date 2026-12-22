# ARM0 superblock tiers (`crates/nord-arm/src/machine/sb/`)

Status: **skeleton (S0, commit 1b06822a) plus this spec (W1-DOC), 2026-11-28; hot loops (W3-LOOP, section 5.1) and the stage-2 loop-watch (section 5) implemented, tests green, nothing on by default.** Bean [ns4-arm-sb](../../.beans/ns4-arm-sb--arm0-superblock-tiers-and-exact-idle-skipping-v2.md). Decision: none yet. W4-DOC records one; until it does, the deferral of translation in [D245](../decisions/D245-arm0-runs-in-a-native-rust-armv5te-core-cratesnord-arm-not.md) and [D250](../decisions/D250-arm0-interpreter-gets-a-predecode-cache-with-page.md) stands and nothing here is on by default. Design, cost model, work packages and risks: [arm0-jit-design](../research/arm0-jit-design.md). Baseline this builds on: [arm0-runtime](arm0-runtime.md), [arm0-rust-runtime](../research/arm0-rust-runtime.md).

Code: `crates/nord-arm/src/machine/sb/` (tier 2, safe Rust; `native/` is tier 3, feature `sb-native`), `crates/nord-arm/src/mem/raw.rs`, `crates/nord-tools/src/bin/arm_sb_bench.rs` (counters, gate G0), `arm_sb_ab.rs` (A/B, gates G2 and G3), `arm_sb_prof.rs` (executor profile and host-instruction counters, section 13; dispatch counters behind the cargo feature `sb-prof`).

Every speed figure in this spec is a model (`ASSUMED`) until gates G2 and G3 have run. At the skeleton every lowerer and executor family is a stub that returns "not handled", so each instruction becomes a `GENERIC` uop and the stack equals the interpreter by construction (`skeleton_stack_equals_the_interpreter_on_a_synthetic_program`); the work packages of section 11 replace the stubs one file at a time.

## 1. Scope and tiers

| Tier | What | Default | Switch | Role |
|---|---|---|---|---|
| T0 | `Cpu::step` per instruction (`Machine.predecode = false`) | kept | none | the oracle |
| T1 | predecode cache, `run_cached` (blocks of 7.8 instructions, EMPIRICAL) | on | none | baseline and cold code |
| T2 | trace superblocks over a flat `Uop` IR, chained exits, exact idle skipping v2 | off | `SbConfig.enabled`, `NS4_SB=1` | portable fast tier, executor of `GENERIC`, in-process oracle of T3 |
| T3 | Cranelift native code compiled from the same `Sb` | off | cargo feature `sb-native` and `NS4_SB_NATIVE=1` | performance tier |

* Every tier works in place on the same `Cpu` and `SysBus`. Switching converts nothing; at every exit the state equals the interpreter's state after the same number of instructions.
* Fallback ladder: T3 exit or compile failure falls to T2, a missing trace to T1, `predecode = false` is T0. Each step is a configuration switch or a runtime condition (executable memory unavailable, `bus.probing`, Thumb, hooked page, misaligned pc, budget below `n_guest`).
* Runtime switches, all default off, no other feature flag exists: `NS4_SB=1` (tier 2 with all peephole passes, default hotness 24), `NS4_SB_IDLE2=1` (idle v2), `NS4_SB_NATIVE=1`, `NS4_SB_HOT=n`, `NS4_SB_VALIDATE=n`. `SbConfig::on()` (tests, tools) is tier 2 with `hot = 0`.
* No existing code path calls into `sb` until W4-SEAM wires `Machine::run_tier` (at most 30 changed lines in `machine/{mod,fastrun,idle}.rs`, section 6). The skeleton edits existing files only by one `pub mod sb;`, `#[cfg(feature = "sb-native")] mod raw;`, the `pub(super)` visibility of `same_state` and `Machine::probe_loop` in `machine/idle.rs`, and Cargo features.

Not translated:

| Item | Handling |
|---|---|
| Thumb | `bx` and loads into `pc` with bit 0 set exit with `cpu.thumb = true`; T1 and T0 run Thumb. A Thumb front end only if the dynamic Thumb share exceeds 3 % (counter in G0). |
| MMU, TLB, caches, permissions | Not modelled (VA = PA, CP15 is a stub, all pages RWX, ASSUMED by `mem.rs`). Nothing to invalidate on `mcr c7/c8`. If an MMU model is added, section 6 must grow. |
| WFI | 0 encodings in the benchmark images; `mcr p15,0,rd,c7,c0,4` is `GENERIC` and raises `Fault::Wfi` exactly as before. |
| `MUL`, `MLA` | Lowered to `MUL`, `MULS`, `MLA`, `MLAS` (ids 108..=111, WP W2-MUL). |
| Long multiplies, halfword multiplies and the other `SLOW` classes | `GENERIC` (no kind id allocated). |
| Page mapping | The tier never maps a page (I9). |

## 2. Invariants

Every work package obeys these. "Pinned by" names the test or file that holds the rule at the skeleton; rows marked with a package are pinned by that package's tests when it lands.

| # | Rule | Pinned by |
|---|---|---|
| I1 | A trace depends only on code words and folded literal words, never on register or flag values; no speculation. `call_preserving` restoring the `Cpu` cannot invalidate a trace. | `Sb::words`; `the_skeleton_builds_one_generic_end_trace_that_snapshots_its_word`; W1-FLOW (`words` equals memory) |
| I2 | No uop other than `GENERIC*` and `EXIT*` reads or writes `r15`. Pc-dependent constants (`add rd,pc,#x`, `bl` link, literal loads) are folded at build time; every other use of `r15` is `GENERIC`. Enforced twice: each lowerer returns `Lowered::Generic`, and `decode::lower_or_generic` overrules any lowering whose uops still name `r15` (`decode::touches_r15`, which also catches `r15` in an `STM` list and `rd >= 14` of `ldrd`/`strd`). | `a_uop_that_names_r15_is_overruled_into_one_generic` |
| I3 | `done`, `last_pc` and `n_guest` are static; `cpu.insns` changes only at exits. | `straight_line_generic_uops_end_in_a_direct_exit_with_the_static_counts`, `exit_targets_follow_the_exit_kind`; L6 |
| I4 | The flag nibble `f = n<<3 \| z<<2 \| c<<1 \| v` (layout of `Cpu::nzcv`) is authoritative inside the executor; `cpu.n/z/c/v` are written at every exit and around `GENERIC`; `q`, `thumb`, `irq_off`, `fiq_off`, `mode`, `spsr`, `cp15_ctrl` change only inside `GENERIC` and `MSR_C`. | `pack_and_unpack_round_trip_and_touch_only_the_four_flags`, `the_flags_survive_the_nibble_round_trip_through_generic_uops` |
| I5 | Memory effects occur in guest order through the `SysBus` accessors with `bus.pc` set to the accessing instruction, so device models, the poll breaker, probing and auto-mapping behave exactly as in T1. | `SbBus::set_pc`; W1-XMEM (ordered access log on a logging bus) |
| I6 | A store that leaves `stale_code` non-empty ends the trace before the next uop. | `a_store_into_decoded_code_leaves_through_the_early_exit_before_the_next_uop` |
| I7 | A trace is entered only when `left >= n_guest` and none of its pages holds `until` or `stop`. | `run_sb_full_equals_run_on_a_program_with_until_and_stop`; W2-DRV |
| I8 | Anything not lowered is `GENERIC`, executed by the interpreter's own `exec_decoded`. A missing lowering costs speed, never exactness. | `an_unlowered_instruction_becomes_one_generic_uop` |
| I9 | The tier never maps a page: building reads only mapped, unhooked pages. | `nothing_is_built_on_unmapped_hooked_or_misaligned_code_and_nothing_is_mapped` |
| I10 | T3 native code calls no Rust function and exits to the driver for anything outside its fast path. | `native/abi.rs` tests; W2-NMEM |
| I11 | No stale page is lost: pages that go stale while the real `SbState` is taken out are recorded by the placeholder and forwarded before the next drain. The driver drains after every trace run whatever the exit kind, so a chain never continues into a trace that just died, and after every tier-1 slice (`run_cached` pops `stale_code` itself, so that drain is the only place the page reaches the state; mutant 660). The `absorb_pending` call in `drain_stale` needs `Machine::sb` and waits for W4-SEAM. | `pages_that_go_stale_while_the_state_is_out_reach_it_when_it_is_put_back`, `a_placeholder_records_pages_once_and_touches_nothing_else`, `a_tier_one_store_into_a_traced_page_is_seen_by_the_next_dispatch` |

Real-time rule (`.agents/rules/dsp-and-realtime.md`): trace building, compilation, revalidation and every `HashMap` or `Vec` growth of the cache happen in the dispatch path of `Machine::run`, which on the audio thread runs ahead of `process_block`; the engine's `process_block` and `render_frame` never call into this module. A page going stale is rare (program load, SRAM overlay); the only allocation it causes outside the cache is the first push to `SbState::pending`.

`unsafe` is denied in `machine/sb/mod.rs`. Only `native/rt.rs` allows it (code-pointer transmute, the C-ABI call, `unsafe impl Send` of the JIT module). `mem/raw.rs` returns raw pointers, which is safe to do.

## 3. Structures (`uop.rs`, `uop/{k,fused}.rs`, `cache.rs`, `hot.rs`, `mod.rs`)

All indices; raw pointers exist only in `native/` and `mem/raw.rs`.

### 3.1 `Uop`

16 bytes, `repr(C)` (`a_uop_is_16_bytes`): `kind, cond, rd, rn, rm, rs, sh, n: u8`, `imm: u32`, `pc: u32`. `pc` is the guest address of the first covered instruction (written to `bus.pc` before an access, and the fault pc). Lowerers emit unconditional uops; the builder wraps a conditional instruction in a `PRED` (`decode::wrap_pred`) and `pred.rs` merges runs.

Conventions pinned by S0:

| Rule | Detail |
|---|---|
| Early-exit index | A memory uop and `GENERIC` keep the index of their early (`Stale`) exit in `cond`; every control uop (`GUARD`, `GUARD_REG_EQ`, `LOOP_BACK`, `EXIT*`, `GENERIC_END`, fused guards) keeps it in `rs`. `Uop::exit_idx` and `Uop::set_exit_idx` hide the difference. The trace builder allocates early exits; the lowerers cannot (they see no exit table). |
| `n` | Guest instructions the uop covers: 1, 2 when fused, 0 for `PRED` and pure control uops. An instruction that lowers to several uops puts `n = 1` on the first and `n = 0` on the others. Summing `n` over the uops of a path in program order (a `PRED` body included: a failing condition still retires) gives the `done` of the exit that path leaves through. Bookkeeping for validators and the fuser, never an input of an executor (counts come from `Exit::done`, I3). |
| Specialised uops | Non-S specialised uops keep `sh = 0` (the fuser relies on it). |
| Fused uops | `fuse_pair(a, b)` is the only constructor (W2-PEEP decides when to call it), `expand(u)` the only decoder and the definition: executed in order, `bus.pc` set per access, the second uop reading the state the first left. Executors and native lowerers call `expand` or are tested against it. |
| Page numbers | `Sb::pages` holds `addr >> 12`, the unit of `Mem::stale_code`. |
| Registry | `k::family(kind)` is the static table every dispatcher (executor, native codegen) goes through, so no package edits another's file to register itself. An unknown id is `unreachable!`; `every_id_is_either_registered_to_one_family_or_unreachable` enumerates all 256. |

Kind ids (`k::COUNT = 165`, `k::DEFINED = 145`; the gaps 129..=143, 155..=159 and 165..=255 are reserved, not allocated):

| Ids | Family (executor) | Kinds |
|---|---|---|
| 0..=95 | `Dp` (`exec_alu`) | generic data processing, `k::dp(form, opcode, s) = form*32 + opcode*2 + s`; form 0 immediate, 1 register shifted by immediate, 2 register shifted by register; equal to the predecode handler ids (`the_generic_dp_ids_match_the_predecode_handler_ids`) |
| 96..=107 | `Dp` | specialised: `MOV_IMM MOV_REG MVN_IMM ADD_IMM SUB_IMM ADD_REG SUB_REG CMP_IMM CMP_REG TST_IMM TST_REG ORR_IMM`, same semantics as the generic id they replace |
| 108..=111 | `Dp` | `MUL MULS MLA MLAS` = `k::mul(acc, s)` = `108 + acc*2 + s`: `rd = rm * rs (+ rn)` modulo 2^32, N and Z from the result when S, C and V untouched (ARMv5), as `Cpu::arm_mul` cases 0 and 1; one instruction like any other (`Exit::done`) |
| 112..=128 | `Mem` (`exec_mem`) | `LDR_IMM LDRB_IMM STR_IMM STRB_IMM LDR_REG LDRB_REG STR_REG STRB_REG` (112..=119), `LDRH LDRSH LDRSB STRH LDRD STRD` (120..=125), `LDM STM` (126, 127), `LDR_ABS` (128) |
| 144..=154 | `Flow` (`exec_flow`) | `PRED GUARD GUARD_REG_EQ LOOP_BACK EXIT EXIT_REG EXIT_REG_ARM GENERIC GENERIC_END MRS MSR_C` |
| 160..=164 | `Fused` (`exec_flow`) | `CMP_GUARD_I CMP_GUARD_R TST_GUARD_I MOV_PAIR LDR_PAIR` |

Operand layout:

| Kind | rd | rn | rm | rs | sh | imm |
|---|---|---|---|---|---|---|
| DP generic | dest | first operand | Rm (forms 1, 2) | Rs (form 2) | form 1: `type<<5 \| amount (0..31)`, special encodings (LSR/ASR #0 = 32, ROR #0 = RRX) resolved by `alu::shift(.., imm = true)`; form 2: `type<<5`; form 0: bit 0 = 1 when rot == 0 (shifter carry = C) | form 0: rotated immediate |
| DP specialised | dest | first | Rm | | | immediate |
| `MUL MULS MLA MLAS` | Rd (instruction bits 19..16) | accumulator (bits 15..12; 0 for `MUL`) | Rm (bits 3..0) | Rs (bits 11..8) | | |
| `LDR/LDRB/STR/STRB` (`_IMM`, `_REG`; a register offset shifted by `ROR #0` = RRX stays `GENERIC`) | Rd | Rn | Rm (reg offset) | flags: b0 U (add), b1 P (pre), b2 WB (`!P \|\| W`) | reg offset: `type<<5 \| amount` | 12-bit offset |
| `LDRH LDRSH LDRSB STRH LDRD STRD` | Rd | Rn | Rm | flags as above plus b3 REG | | 8-bit offset |
| `LDM`, `STM` (S bit and empty list stay `GENERIC`) | | Rn | | flags | popcount | register list |
| `LDR_ABS` (literal on an unfolded page) | Rd | | | | | absolute address |
| `PRED` | | | | | | skip count (`cond` = condition 0..=13; skips the next `imm` uops when it fails) |
| `GUARD` | | | | exit index | | 0 (leaves through exit `rs` when condition `cond` holds) |
| `GUARD_REG_EQ` (inlined return) | | Rn | | exit index | | expected value (takes the exit when `r[rn] != imm`) |
| `LOOP_BACK` | | | | exit index | | (re-enters at uop 0 while `left >= acc + n_guest`, else takes the exit) |
| `EXIT`, `EXIT_REG` (`bx`, interwork), `EXIT_REG_ARM` (`mov pc,rm`, no interwork) | | Rn | | exit index | | |
| `GENERIC` (non-ender), `GENERIC_END` (ender, then a `Dynamic` exit) | | | | exit index (END) | | instruction word; `GENERIC` keeps its early exit in `cond` |
| `MRS`, `MSR_C` (`cpsr_c` immediate or register, T never written, `mode_changes` counted) | Rd | Rm | | b0 = SPSR (`MRS`) or immediate form | | rotated immediate |

Fused uops (`uop/fused.rs`) are each defined as their unfused expansion, `n = 2`, the second instruction at `pc + 4`: `CMP_GUARD_I` = `CMP_IMM ; GUARD`, `CMP_GUARD_R` = `CMP_REG ; GUARD`, `TST_GUARD_I` = `TST_IMM ; GUARD` (the guard leaves through exit `rs` on condition `cond`; its `done` and `last_pc` already count the branch), `MOV_PAIR` = two `MOV_IMM` (`rd`, `rn` = second destination, `imm = a | b << 16`, each below 2^16), `LDR_PAIR` = two `LDR_IMM` with a shared base `rn` (`rd`, `rm` = second destination, no write-back, `imm = a | b << 16`, each below 2^12).

### 3.2 `Exit` and `Sb`

`Exit { kind, reg, done: u16, target, last_pc, link: SbId, ic_pc: [u32; 2], ic_id: [SbId; 2], hits }`. `Sb { entry, pages: [u32; 4], n_pages, n_guest: u16, uops, exits, words: [(address, word)], live, enters, native }` (`Sb::from_parts` derives `pages` from `words` and enforces `MAX_UOPS = 128`, `MAX_EXITS = 64`, `MAX_PAGES = 4`).

* `done`: guest instructions executed from the start of the current iteration through the last one retired on this path. `last_pc`: its address (becomes `bus.pc`). `n_guest`: the most instructions on any path, one full loop iteration included. `words`: every guest word the trace was built from, folded literals included (the basis of revalidation).
* A trace is single entry with side exits and at most one loop-back to its head.

| `ExitKind` | Target | Taken when | Driver after the run |
|---|---|---|---|
| `Direct` | constant `target` | a trace that ends at a static branch or at a cap, the side of a `GUARD`, `EXIT` | patch `link`; chain if the successor is live and passes the entry tests |
| `Indirect` | `r[reg]`: bit 0 sets `thumb` and the target is `& !1`, else `& !3` | `EXIT_REG` (`bx`) | two-way inline cache, patched after the first lookup |
| `IndirectArm` | `r[reg] & !3` | `EXIT_REG_ARM` (`mov pc,rm`) | as `Indirect` |
| `Dynamic` | `cpu.r[15]` after the instruction | `GENERIC_END`, a faulting ender included (the instruction is counted; the fault stays in `cpu.fault`) | re-dispatch |
| `Fault` | reserved, never emitted | | the driver takes `cpu.fault` after every run whatever the exit kind |
| `Stale` | static: the pc after the instruction | a store left `stale_code` non-empty (memory uops and `GENERIC`) | break, drain, re-dispatch; never chain |
| `LoopBack` | static: the entry | the budget cannot cover another iteration, or `watch` is set (the executor then leaves after every lap) | patch `link`, chain; T1 finishes the budget |
| `Watch` | the dispatch point | reserved: no builder or executor emits it (the watch leaves through the `LoopBack` exit, see section 5); the driver still treats it as a watch return | `watch.hit = true`, return to the idle driver |

The exit is applied by whoever runs the trace (executor or native epilogue) before it returns: `cpu.insns += done` (plus the loop accumulator), `*left -= done`, `cpu.r[15] = target`, `bus.pc = last_pc`, the flag nibble written back. `RunOut { exit, target }` only names the exit and the new pc. Two reserved `RunOut::exit` values are never indexes of `Sb::exits`: `backend::EXIT_SLOW = u16::MAX` (nothing ran and nothing was applied, e.g. `bus.probing`: the driver runs the trace with `exec::run_sb`) and `backend::EXIT_STEPPED = u16::MAX - 1` (native code left to the interpreter, which stepped one instruction; applied, no link is patched, the driver re-dispatches at `target`).

### 3.3 Cache, hotness, state

| Item | Role |
|---|---|
| `SbCache` (`cache.rs`) | arena `Vec<Sb>` (a dead trace keeps its slot so ids stay stable but frees its uops, exits and words); lookup by entry pc; `covering(page)`; `is_live` (a link or inline-cache entry to a dead trace is never followed); `volatile` pages; `uops_total` against `uop_cap` (flush all on overflow, done by the driver). The skeleton uses hash maps; W1-CACHE replaces them with `at: per page Box<[u32; 1024]>` (word to `SbId + 1`) and `by_page: Vec<Vec<SbId>>`, after which `lookup`, `covering` and `on_stale` allocate nothing past a page's first insert, and adds a per-page change counter (the volatile rule) and an `epoch`. |
| `HotTable` (`hot.rs`) | dispatch counts per pc (`bump`, `reset`, `mark_failed`, `failed`); W1-CACHE moves them to per page `Box<[u16; 1024]>`. |
| `SbState` (`mod.rs`) | `cfg, cache, hot, stats, watch, backend: Option<Box<dyn Backend + Send>>`, `placeholder`, `pending: Vec<u32>`. `Clone` keeps `cfg` and drops everything else, so a cloned `Machine` starts cold but correct. `SbState` and `Machine` are `Send` (`the_state_and_the_machine_stay_send`). |
| Placeholder protocol (`stale.rs`) | The driver takes the real state out with `SbState::take_real(&mut m.sb)`, which leaves a placeholder. While it is out, `on_stale` on the placeholder only records the page (deduplicated) in `pending`; `absorb_pending` forwards the records to the real state and `put_back` ends the borrow. A stale page therefore reaches the real state even when a nested `Machine::run` (`call_preserving`, `inject_irq`, a hook) pops `stale_code`. The placeholder is inert (`cfg.enabled` false), so a nested run stays in T1, which is exact. |

Constants, all `ASSUMED`: chosen from the 7.8-instruction block length (EMPIRICAL, PR 689 counters) and the 2 KB hot routine of the heavy stretch; the first counters run (gate G0) fixes them, `NS4_SB_*` overrides them.

| Constant | Value | Meaning |
|---|---|---|
| `hot` | 24 | dispatches of a pc before a trace is built there |
| `slice` | 32 | instructions per T1 stretch between dispatch points |
| `max_uops`, `max_guards`, `max_pages` | 128, 6, 4 | trace caps (never above `MAX_UOPS`, `MAX_EXITS`, `MAX_PAGES`) |
| `inline_depth` | 2 | nested `BL` calls inlined |
| `builds_per_run` | 4 | traces built per `Machine::run` call at most (about 512 lowered instructions) |
| `uop_cap` | 4,000,000 | uops (64 MB) in the cache before it is flushed |
| `volatile_after` | 4 | a page whose code words really changed more often than this becomes T1 only |
| `validate_cases` | 0 | random states per new trace (L4); the real-firmware CI job uses 8 |

## 4. Execution

### 4.1 Driver (`run.rs`)

`run_fast(m, sb, limit, until, stop) -> Option<Fault>` replaces the `run_cached` call of `Machine::run` with the same contract: it runs at least one instruction or returns. `limit` is an absolute `cpu.insns` value.

```
loop:
  drain_stale(m, sb)                                   // forward stale_code to sb.on_stale, then m.drop_stale_code()
  pc = cpu.r[15]; left = limit - cpu.insns
  if left == 0 or pc & 3 != 0 or cpu.thumb or pc == until or pc == stop or HOOK_X on pc's page: return None
  if id = cache.lookup(pc) and sb[id].n_guest <= left and no page of sb[id] holds until/stop:      // I7
      run the chain: backend.run(id) if compiled, else exec::run_sb        // T3 else T2
        apply the exit; after ANY exit kind: take cpu.fault -> return it; drain_stale
        EXIT_SLOW -> run the same trace with exec::run_sb;  EXIT_STEPPED -> re-dispatch at target, never link
        Stale -> re-dispatch;  Watch -> watch.hit = true; return None
        Direct/Indirect/IndirectArm: patch link or inline cache, bump hits; continue the chain only into a live
          successor that fits the budget, passes the until/stop test and is aligned, ARM state, unhooked
      continue
  if hot.bump(pc) >= cfg.hot and builds < cfg.builds_per_run and not hot.failed(pc):
      trace::build -> mark_code(pages), cache.insert, optional backend.compile, optional validate_trace; builds += 1; continue
      on None: hot.mark_failed(pc)
  r = m.run_cached(min(limit, cpu.insns + cfg.slice), until, stop); drain_stale; if r is Some(fault): return r
```

* Hotness is sampled at dispatch points (T1 slice boundaries and trace exits). A loop of period P is sampled at the pcs that are multiples of `slice` modulo P, so every loop is found; a trace may start mid-block, which is harmless because traces depend only on code words (I1).
* No taken-branch profile is collected: static layout (backward taken, forward not taken). A guard exit whose `hits` exceed half the trace's `enters` after 64 entries triggers one rebuild with the prediction flipped; other hot side exits grow side traces through `hot.bump` on their target.
* `run_sb_full(m, sb, max, until, stop_pc)` copies the outer loop of `Machine::run` (hooks, `until`/`stop`, budget, plain step) and calls `run_fast` where `run` calls `run_cached`. It is the entry for tests and tools before the seam and stays as the equivalence oracle after it.

### 4.2 Trace formation (`trace.rs`, `lower_*.rs`)

| Step | Rule |
|---|---|
| Per instruction | `decode`; control flow (`Insn::is_ender`) goes to `lower_flow`, everything else to `decode::lower_or_generic` (static registry: `lower_dp`, `lower_mem`, the predicate wrap, the `GENERIC` fallback). |
| Follow | Unconditional `B` and `BL` (`BL` emits `MOV_IMM r14, pc + 4`, inline depth up to 2; at depth > 0 the callee's `bx lr` becomes `GUARD_REG_EQ r14 == return pc` and the trace continues); the predicted side of `Bcc` (the other side is a `GUARD` exit). |
| End | An indirect branch (`EXIT_REG`, `EXIT_REG_ARM`), a generic ender (`GENERIC_END`), an unmapped or `HOOK_X` page, or a cap (128 uops, 6 guards, 4 pages). |
| Loops | Returning to the start pc emits `LOOP_BACK`; returning to another pc already in the trace ends with an `EXIT` (no inner loops). Conditional `BL` is `GENERIC`. |
| Literals | A pc-relative load folds to `MOV_IMM` when the literal's page is mapped, unhooked and added to the page list; the word goes to `words`. |
| Faulting forms | Odd `Rd` for `ldrd`/`strd` and `r14` pairs stay `GENERIC`. So does a register offset shifted by `ROR #0` (RRX): it reads the carry flag, which the memory arms do not have, and `exec_mem::reg_offset` panics on it. |
| After each instruction | The builder allocates the early exit of every store uop and every `GENERIC` (static `done`, `last_pc`) and stores its index with `Uop::set_exit_idx`. |
| Passes | `fuse::run`, `flagopt::run`, `pred::run`, in this order, each gated by its `BuildOpts` flag. Each preserves state against the unpassed trace and never changes the `done` or `last_pc` of an exit. |

### 4.3 Executor (`exec.rs`, `exec/flat.rs`, `exec_alu.rs`, `exec_mem.rs`, `exec_flow.rs`)

One `loop` over the uops (a slice that shrinks, `exec/flat.rs`) with `cpu.r`, the flag nibble `f` and the loop state in locals. The loop is one `match u.kind` over every defined id: the 96 generic data-processing ids through the literal table `exec_alu/table.rs` (`flat_dp!`, pinned to `k::dp` by `the_flat_table_calls_the_arm_of_its_own_id`), every other id to an inline arm. The family entry points (`exec_dp`, `exec_mem`, `exec_flow`) are thin matches over the same inline functions, so the arm tests, the mutation sites and the differential suites that call them cover the loop (`the_flat_loop_equals_the_family_entry_points_*` compares both on random operands for every Dp and Mem id).

* Data processing arms are monomorphised per `(OP, S, FORM)` const generics like the interpreter's `h_dp`; the semantics are those of `Cpu::dp_exec` (logic ops keep V and take the shifter carry, subtraction and compare use `sub_c` (equal to `alu::add_c(a, !b, true)`, `sub_c_equals_add_c_of_the_complement`), `adc`/`sbc`/`rsc` use `alu::add_c` with the pre-instruction C).
* Memory arms are generic over `SbBus` and call the same `read32/write32/...` as the interpreter's handlers: word loads rotate by `8 * (a & 3)`, stores use `a & !3`, halfword `a & !1`, write-back is skipped on a load with `rn == rd`. `bus.set_pc(u.pc)` precedes every access (I5). After a store, `bus.stale()` ends the trace through the uop's early exit (I6).
* `PRED` skips the next `imm` uops when its condition fails. `GENERIC` and `GENERIC_END` first try `exec_flow/fast.rs`: the instruction classes the profile shows running in the interpreter (`UMULL UMLAL SMULL SMLAL` with S, `ldm{cond} rn{!}, {.., pc}` without S, `bl{cond}`, `clz`) are restated on the registers and the nibble for the encodings they can state exactly; a `pc` operand, `cond == 0xF` or any other word returns to the old path (`exec_pure` / `exec_decoded` on the nibble spilled to `cpu`). `GENERIC` leaves through its early exit when a store made code stale; `GENERIC_END` leaves through its `Dynamic` exit and a fault stays in `cpu.fault`.
* `LOOP_BACK` adds the iteration length to a local accumulator and re-enters while `left >= acc + n_guest`. After each lap of a counted loop (`Sb::shape`, section 5.1) it also skips the laps it can prove, `loopshape::skip`, and leaves room for one real lap.
* With the cargo feature `sb-prof` the loop counts dispatches by kind, by adjacent pair and the words handed to the interpreter (`exec/prof.rs`, thread-local, zero cost without the feature).

### 4.4 Budget

Entry requires `left >= n_guest` (I7), so no trace stops mid-way; the last stretch of a budget runs in T1 with the exact limit (`run_cached` already honours it). A conditional instruction whose condition fails still counts one instruction (static `done`).

## 5. Idle skipping v2 (`idle.rs`, `loopwatch.rs`)

The existing rule (`machine/idle.rs`, [arm0-runtime](arm0-runtime.md)) is exact: from state `S0`, if after `L` instructions the registers, CPSR, SPSR and CP15 control equal `S0` and no store changed memory, no device page was touched, no hook ran and no unmapped page was mapped, `k * L` instructions are skipped. Idle v2 changes only the schedule and the comparison granularity. It reuses `same_state` and `Machine::probe_loop`, never a copy.

| Stage | Change | Exactness argument | Owner |
|---|---|---|---|
| 1 (T1 only, no trace needed) | `probe_idle_v2`: call `same_state` only when `r[15] == start.r[15]`; hoist the `HOOK_X` and `stop_pc` checks to page changes; after a failed probe grow the next slice geometrically past `MAX_SLICE` (up to 2^20, never past the tick end) | `same_state` compares `r`, which contains `r[15]`, so equal pc is a necessary condition and the first matching instant is unchanged; the skip itself is untouched; a larger slice only delays the next probe | W1-IDLE |
| 2 (needs T2, `cfg.enabled`) | the *window* of `loopwatch.rs` (implemented, differential tests vs `Machine::run_tick_idle` per tick): take `S0` at the end of a slice, `bus.probing = true`, `watch = { armed, pc: S0.pc }`, run `run_fast` (the watch makes a loop trace return to the driver after every lap) for at most `MAX_PERIOD` instructions, compare `same_state` whenever `pc == S0.pc` and `bus.impure` is clear, skip `k * L` by the rule above; no window when the trace at the pc is a counted loop (section 5.1) | every instruction of a window is real execution, so wherever it ends the state is the interpreter's; a skip needs `same_state` between two instants `L` apart with nothing impure in between (the same `SysBus` instrumentation as stage 1), which makes the loop periodic with period `L` (a multiple of the minimal period when the watch point is visited every second lap); the instants compared are a subset of the interpreter's, so a missed loop costs speed only | W3-LOOP |

Watch contract between W2-DRV and W3-LOOP: while `SbState::watch.armed` the driver passes `watch = true` to the executor and, at every dispatch point with `pc == watch.pc`, sets `watch.hit` and returns; `run_sb` leaves a `LOOP_BACK` through its own exit (kind `LoopBack`, target the loop head) after every lap in that case, never through an exit of kind `Watch` (decided with the interpreter as oracle, `run/watch_tests.rs`). The dispatch point at `watch.pc` counts only after at least one instruction of the current `run_fast` call: arming at pc `P` and calling at `P` runs the loop once instead of returning at once; `run_sb_full` ends the call with `Stop::Budget` when it sees `watch.hit`. W3-LOOP reads and writes only `SbState::watch` and the `Machine`. `run_tick_idle_v2` is `Machine::run_tick_idle` built from the stage-1 and stage-2 functions (it must not call `run_tick_idle`: the seam forwards that function here, so it would recurse).

Equivalence to the current path is proven per tick, not only per phase: the per-tick state hash of idle v2 equals the current `run_tick_idle` for all 1,900 ticks at five budgets (gate G1). Zeroing the 64 KB of low memory only when dirty (about 1.5 to 2 us per tick, ASSUMED) needs a `HOOK_W` dirty flag inside `SysBus::on_write`, an existing file; it is follow-up F6 for the seam owner, not in this work.

### 5.1 Hot loops: native laps, loop shapes, closed-form skip (`loopshape.rs`, `exec_flow.rs`)

A trace that returns to its own head ends in `LOOP_BACK` and the T2 executor runs it as a native loop (`Lap`, section 4.3): a lap costs the uops of its body with no dispatch in between, and the budget test `left >= acc + n_guest` is the interpreter's budget (the lap that does not fit is left to T1, which honours the exact limit). Deadlines are the driver's: an `until` or `stop_pc` on a page of the trace keeps the trace from being entered (I7, `chain::enterable`; such a loop runs in T1, which is the exact rule, kept); the timer interrupt is injected at tick boundaries only; a store into the trace's pages ends it through the store's `Stale` exit. `Sb::from_parts` classifies the loop once (`Sb::shape`, `loopshape::classify`):

| Shape | Body before `LOOP_BACK` | Closed form |
|---|---|---|
| `Counted`, down | `subs rc,rc,#k`, guard EQ (`bne`); or `sub rc,rc,#k`, `cmp rc,#T`, guard EQ (unfused or `CMP_GUARD_I`) | `j` laps at once: `rc -= j * k`, `acc += j * lap` |
| `Counted`, up | `add rc,rc,#k`, `cmp rc,#T`, guard EQ (`bne`) or CS (`blo`), unfused or fused; `adds` with guard EQ | `rc += j * k` |
| `Poll` | one plain load (no write-back, `rd != rn`), a compare or test of `rd`, a guard (`ldr/cmp/bne`) | none in the executor: a poll loop is pure only if its load hits plain RAM, which is the idle rule's question; it keeps iterating natively and the stage-2 window (section 5) skips it |
| `Other` | anything else, including every loop with a store, a `GENERIC`, a `PRED`, a second register write or a signed exit | none |

`Counted::safe_laps` is the number of laps before the first exit and before `rc` wraps (down: `(c0 - T) / k - 1` when `k` divides `c0 - T` and `T < c0`, else `c0 / k`; up, EQ: `(T - c0) / k - 1` when `k` divides it and `T > c0`, else `(0xFFFF_FFFF - c0) / k`; up, CS: `(T - c0 - 1) / k`, 0 when `T <= c0`). `skip` takes the smaller of that and the laps the budget has room for after reserving one real lap (`(left - acc - n_guest) / lap`), so the lap that sets the final flags, the lap that leaves and every lap that wraps run natively. The body has no memory uop, `GENERIC`, `PRED` or `r15`, so a lap writes only `rc` and NZCV and its guard reads only the compare of `rc`. Check: `the_safe_laps_are_exactly_the_laps_that_continue_without_wrapping` (brute force over more than 3,000 cases against lap-by-lap iteration).

Exactness checks, all against the interpreter. `loopshape/diff.rs`: 33 loop programs (every counted form with counters that hit the limit, miss it, start past it and wrap; a prologue; code rewritten after the loop; extra updates; a store into the code page; memcpy; polls) through the cacheless trace driver and the cached driver (also with a trace cap of 3 uops), each with a first slice of every length from 1 to 14 (1 to 9 capped) followed by a second slice; seeded schedules with `until`, `stop_pc` and hooks; long runs whose budget expires at four offsets of a skipped stretch. `loopwatch/tests.rs`: whole ticks of the stage-2 tick against `Machine::run_tick_idle` on the six idle programs, 120 generated programs (idle tails of period 1 to 40, polls, device reads, WFI) and a patch made by the interrupt handler (needs the revalidation of the tail: without it tick 2 differs, checked). Mutants `640..=649` (this package's block of the shared `600..=699`): 640 a falling counter moved up, 641 the exit lap skipped, 642 budget room ignored, 643 skipped laps not counted, 644 a rising counter may wrap, 645 an extra uop accepted, 646 an at-least exit treated as an equality, 647 skip without the state test, 648 impurity ignored, 649 one period too many. Each is killed by a named suite: `loopshape/kills.rs` (`shapes` or `closed form` first; the executor sweep alone kills all of 640 to 646) and `loopwatch/tests.rs` (`idle programs`, `generated programs`).

Deterministic counters: uops dispatched by `run_sb` from the first lap to the `b .` (test `the_dispatch_counters_of_the_spec_rows_are_these`; `SbConfig::on()`, `hot = 0`, a run of exactly the loop's instructions, the closed form off against on; counters only, no wall clock was taken and none is claimed):

| Loop | Laps | Instructions | Uops before | Uops after | Per lap before / after |
|---|---|---|---|---|---|
| `subs rc,rc,#1 ; bne` from 1000 | 1000 | 2000 | 2999 | 5 | 3.0 / 0.005 |
| `subs rc,rc,#3 ; bne` from 3000 | 1000 | 2000 | 2999 | 5 | 3.0 / 0.005 |
| `sub rc,rc,#1 ; cmp rc,#0 ; bne` from 1000 | 1000 | 3000 | 2999 | 5 | 3.0 / 0.005 |
| `add rc,rc,#1 ; cmp rc,#1024 ; bne` from 0 | 1024 | 3072 | 3071 | 5 | 3.0 / 0.005 |
| `add rc,rc,#4 ; cmp rc,#1024 ; blo` from 0 | 256 | 768 | 767 | 5 | 3.0 / 0.02 |

The last lap or two of each run is in T1 (the budget ends inside them), so "before" is one lap short of 3 per lap; "after" is the first lap, the skip and one real lap. Not covered: the native tier (`native/`, W3-NINT) has its own `LOOP_BACK`, does not use the closed form and stays exact by iterating; a loop whose `until`/`stop_pc` page is the trace page runs in T1; a window opens only at the end of a slice, so a loop whose head is never at a slice end is found by a later slice (speed only, bounded by the slice doubling of stage 1).

## 6. Events, interrupts, overlays, invalidation

| Event | Handling |
|---|---|
| Timer interrupt | Not asynchronous: `inject_irq` runs the AINTC handler as a nested `call_preserving` at tick boundaries, so no trace is ever interrupted. I1 makes the saved and restored `Cpu` irrelevant to traces. The handler (SRAM) is traced like any code. |
| Budget end, `until`, `stop_pc` | I7; the remainder runs in T1; the `stop`/`until` page test is an exact compare, never a bloom filter. |
| Code hooks (stubs, null-call guard) | Hooked pages are never traced and a trace never follows into one. `add_hook` sets `HOOK_X` through `add_flag`, which queues a `HOOK_C` page in `stale_code`; `on_stale` drops every trace on a page that now has `HOOK_X`. The 1.9 % plain steps (EMPIRICAL, PR 689) stay on `Cpu::step`. |
| Self-modifying code, SRAM overlays, program loads | Every page a trace reads is marked `HOOK_C` (`Mem::mark_code`). A store to it takes the `Mem` slow path, queues the page and clears the flag; the store uop ends the trace (I6); the driver drains the queue into `SbState::on_stale(page, mem)`, which revalidates: it compares each covering trace's `words` with memory, keeps unchanged traces and re-marks `HOOK_C`, drops changed ones, resets links to them and releases their backend code. A `HOOK_X` page drops all. A page whose words changed more than `volatile_after` times is flagged volatile: no traces, T1 only. Stores into the executing trace, the next word or a folded literal's page are covered because the store uop exits before the next uop. The skeleton's `on_stale` is the always-correct subset (drop every trace that read the page). |
| `drop_stale_code` is the single pop | `Machine::drop_stale_code` (called by `run`, `run_cached`, `step_cached`) is the only production pop of `stale_code` (VERIFIED by reading at the design commit; a grep is obligation W4-SEAM). The seam forwards each popped page to `self.sb.on_stale`; the placeholder protocol of section 3.3 covers pops made while the driver holds the state. |
| Device pages | T2 goes through `SysBus` (exact by construction). T3 exits to the interpreter for any flagged page (I10). |
| `Machine::clone`, threads | `SbState::clone` is empty. `Machine: Send` is asserted at compile time (`the_state_and_the_machine_stay_send`); the T3 JIT module is wrapped in a documented single-owner `unsafe impl Send`. |
| Arena reallocation (T3) | Only Rust code maps pages, never native code; `NativeCtl.arena` is refreshed before every native entry. |

The seam (W4-SEAM, after PR 689 and PR 687 are merged or this branch is rebased over them; the only package that edits `machine/{mod,fastrun,idle}.rs`):

```rust
// machine/mod.rs: field, constructor, run() call site, and the method
pub struct Machine { ..., pub sb: sb::SbState }               // Machine::new(): sb: sb::SbState::default()
// in run():  if let Some(f) = self.run_tier(limit, until, stop) { ... }   instead of  self.run_cached(limit, until, stop)
fn run_tier(&mut self, limit: u64, until: u32, stop: u32) -> Option<Fault> {
    if !self.sb.cfg.enabled { return self.run_cached(limit, until, stop); }
    let mut sb = sb::SbState::take_real(&mut self.sb);
    let r = sb::run::run_fast(self, &mut sb, limit, until, stop);
    sb.put_back(&mut self.sb, &mut self.bus.mem); r }
// machine/fastrun.rs, drop_stale_code(): after self.code.drop_page(p):  self.sb.on_stale(p, &mut self.bus.mem);
// machine/idle.rs, run_tick_idle(): first line:  if self.sb.cfg.idle_v2 { take_real; loopwatch::run_tick_idle_v2; put_back; return }
// sb/run.rs drain_stale: first call sb.absorb_pending(&mut m.sb, &mut m.bus.mem)   // the one W4-SEAM line in a W2-DRV file
```

## 7. Exactness contract

Oracle: `Cpu::step` with `predecode = false` on a `SysBus`. The tiers are second and third implementations of the same semantics; they never replace the interpreter, and every doubt resolves to `GENERIC`. A bug in a family costs a revert of that family to `GENERIC`, not a wrong result.

Observable state compared everywhere (`testkit/snapshot.rs`; each field has a test that mutates it and demands a named diff): `r0..r15`, `n z c v q`, `thumb`, `irq_off`, `fiq_off`, `mode`, `mode_changes`, `spsr`, `cp15_ctrl`, `insns`, the fault, `bus.pc`, `Mem::state_hash`, `device_reads`, `poll_hits`, messages (path, comm, words, pc), `auto_mapped(_count)`, `tick_t`, I2C, panel and UART state, and the `Stop` reason.

| Layer | What | Where | Bound |
|---|---|---|---|
| L0 per uop | random state x random word per family (all 96 DP ids x conditions, shift amounts 0, 1, 2, 30, 31, 32, 33, 63, 64, 255, 256, every P/U/W combination, `rn == rd`, unaligned, page-end addresses, `ldm/stm` over a page end, all 16 NZCV), traces of 1 to 3 instructions, against `Cpu::step` on a logging bus (registers, flags, ordered bus access log, `bus.pc`) | `difftest.rs` (`l0_case`, `l0_sweep`) | CI: `NS4_FUZZ_CASES` (default 60) scaling 20,000 words per family; local gate 1,000,000 words per family |
| L1 programs, three-way | plain `Cpu::step`, T1, T1+T2 (T3 when available) on the generator of `testgen.rs` extended with loops, `bl`/`bx lr` pairs, conditional runs, literal loads, stores into the own, next and literal page, hooks added between slices, Thumb entry, undefined words; budgets 1..7 and 1..400 so the budget expires at every uop position; `hot` in {0, 1, 24}; trace caps {1, 2, 3, 128}; `until` and `stop` inside traces | `difftest.rs`, `testgen.rs` | CI 60 programs; local 2,000 or more |
| L2 golden firmware | boot state hash, six phase message digests and state hashes at 200 k, whole-run digests at 150 k, 200 k, 300 k, 456 k instructions per tick (values: design note section 8); at 100 k to 456 k with T2 on, off, `hot = 0`, cap 3, idle v1 against v2 per tick. Goldens are re-derived with T1 on the current main first (OS v1.68 support may change them). Local only, skipped when `target/fw_unpacked` is absent, nothing printed (D20, D128) | `arm-sb-bench` | zero differences |
| L3 lockstep | chunks of 100,000 instructions on boot and every tick: clone the `Machine`, run the reference on the clone, compare; on mismatch restore and halve the chunk to one instruction and report pc, word, register and flag deltas | `shadow.rs` | clean over boot and 6 phases at 5 budgets |
| L4 translation validation | with `validate_cases = K`, every newly built trace runs against the interpreter on K random states over a private mini machine holding copies of the trace's pages; registers biased to 0, 1, `0x7FFFFFFF`, `0x80000000`, `0xFFFFFFFF`, mapped RAM, device pages and unmapped pages; a failing trace is dropped, its entry pc added to the deny list (`hot.mark_failed`) and `shadow_mismatches` bumped (loud by design) | `validate.rs` | K states per trace (CI real-firmware job 8) |
| L5 mutation | at least 40 mutants (flip a carry rule, drop a rotate, swap write-back order, wrong condition polarity, off-by-one `done`, wrong `last_pc`), each a `cfg(test)` branch `if mutants::is_active(N)`; each must be killed by L0 or L1 at the default case count; the comparator has mutants too | `mutants.rs` | kill rate 95 % or more |
| L6 invariants | sum of `done` equals the `cpu.insns` delta; no trace entered with `left < n_guest`; `live` and link consistency after invalidation; every kind id has an arm; every `Exit.done <= n_guest` | tests in `exec.rs`, `cache.rs`, `run.rs` | always on |

Mutant id blocks (reserved so the sites are written in parallel without a clash): 0..=99 W1-DP, 100..=199 W1-MEM, 200..=299 W1-FLOW, 300..=349 W1-XALU (with the multiply sites 314..=317), 350..=399 W1-XMEM, 400..=499 W2-XCORE (400..=449 `exec_flow`, 450..=499 `exec`), 500..=599 W2-PEEP (500..=529 `flagopt`, 530..=559 `fuse`, 560..=589 `pred`), 600..=639 and 660..=669 W2-DRV, 640..=649 W3-LOOP (640..=646 `loopshape.rs`, 647..=649 `loopwatch.rs`), 650..=659 W1-CACHE, 700..=799 comparator (no site yet), 800..=849 W2-NDP, 850..=879 W2-NMEM, 880..=893 W2-NFLOW, 894..=899 W3-NINT (the order of two stores to different words, 894 and 895; the native backend, 896 to 899), 900..=949 W2-MUL.

Central registry (`mutants.rs`: `BLOCKS`, `MUTANTS`, data in `mutants/table.rs`; 261 ids with the `sb-native` feature, 185 without). `mutants/registry.rs` proves, on every test run: ids are unique, ascending and inside one block; every site in the sources (`mutant(<id>)`, `is_active(<id>)`, `pick(<id>,`, `m(<id>)`) is registered and every id has a site; the registry equals the union of the tables the owners keep next to their sites; every id lies in the range of a named kill suite that iterates its owner's table, and each non-native suite passes when the test binary runs it by name. A suite replays its table under `mutants::with(id, ..)` and asserts that a check fails. The native suites (800..=899) skip where `native::available()` is false (only Windows x86_64 is proven), so the registry names them and checks their text and leaves their run to their own tests on the Windows CI job.

T3 adds: its output is compared against the T2 executor on the same `Sb` (an in-process oracle at native speed) before it is compared with the interpreter; an exit sweep (for each trace and each k below its length, force a budget exit after k instructions and compare); the same L0 to L5 with the backend switched. Where `native::available()` is false the native tests assert the fallback instead of skipping. The end-to-end native tests use `NativeBackend::for_evidence()` (any host that passes the executable-memory probe, `host_runs_native()`), so the ubuntu and macos CI runs execute native code and produce the evidence a target needs to join `NATIVE_TARGET_PROVEN`; only the product (`NativeBackend::new`, `attach`) asks `available()`.

Three implementations of one semantics exist (interpreter handlers, T2 arms, T3 lowering). A change to the semantics of `cpu/arm_dp.rs`, `arm_mem.rs`, `alu.rs` or `arm_cached.rs` lands in the same PR as the matching `exec_alu.rs` / `exec_mem.rs` arm and native lowering, or the family reverts to `GENERIC`; L0 and L1 in CI catch drift at bounded cost.

State of the layers at the skeleton: L0 and L1 run on the stub stack (`difftest.rs`, `testgen.rs`, `testkit/`); `shadow.rs` (L3) and `validate.rs` (L4) fail closed (they report that nothing was compared); `mutants.rs` has the switch, the report and the registry of every mutant id (see above).

## 8. Tier 3 native (feature `sb-native`, `native/`)

* **Input and output.** One `Sb` becomes one `unsafe extern "C" fn(cpu: *mut Cpu, ctl: *mut NativeCtl) -> u32` returning the exit index. Registers `r0..r14` read by the trace and the four flags are Cranelift `Variable`s loaded at entry; the dirty subset and the defined flags are stored at every exit; `cpu.r[15]` and `cpu.insns` (`+= done`) are written by the exit epilogue. Field offsets come from `offset_of!(Cpu, ..)`; tests assert them against a live `Cpu`.
* **Memory.** `NativeCtl { table: *const u32, arena: *mut u8, limit: u64, exit: u32, target: u32, pad: [u32; 2] }`. A load is allowed when `((e & MASK_LOAD) - 1) <u MASK_IDX` with `e = table[a >> 12]` (mapped, no `HOOK_R`), a store when the same holds for `MASK_STORE` (no `HOOK_W`, no `HOOK_C`); `MASK_LOAD = 0x8FFF_FFFF`, `MASK_STORE = 0x5FFF_FFFF`, `MASK_IDX = 0x0FFF_FFFF`, asserted equal to `mem::HOOK_*` by a test. Host address: `arena - 4096 + ((e & 0x0FFF_FFFF) << 12) + (a & 0xFFF)`. An access wider than the page remainder, or any failed check, is an exit `Generic` at that pc with the state exact before the instruction; the driver then runs one `Cpu::step` through `SysBus`, drains stale and re-dispatches. Native code never runs while `bus.probing` is set.
* **Flags and conditions.** Computed from SSA operands; a compare followed by a guard fuses to one `icmp`; flag definitions overwritten later in the trace are dead (the rule of `flagopt.rs`).
* **Exits.** `Indirect` and `IndirectArm` exits are native (`ctl.target = r[reg] & !3`, or `& !1` with the `OFF_THUMB` byte store for `bx`). `Dynamic` stays driver-side because the `GENERIC_END` before it is never native. `LoopBack` is a native back-edge with a `cpu.insns + n_guest <= ctl.limit` check. Chaining v1 returns to the driver (about 20 cycles); v2 (spike-gated) patches a link slot and uses `return_call_indirect` with the Tail convention.
* **Lowerers.** A lowerer returns `Unsupported` before it emits anything. A `PRED` whose body is not entirely lowerable is `Unsupported` itself (its pc is the first instruction of the body, so the state before it is exact). `codegen::build_function` returns `None` for a uop list that does not end in a terminated block; the trace then stays on T2.
* **Code memory.** One `JITModule` per backend, 32 MB cap; on overflow the module is dropped after the pass boundary and traces are recompiled lazily (follow-up F7). Compilation happens on the dispatch thread (ASSUMED 150 us per trace, about 4 ms for the heavy region); a bounded SPSC background mode is follow-up F8.
* **Unsafe and dependencies.** Cranelift 0.116 is optional and already in the workspace through `nord-sharc` feature `jit`. Merging `sb-native` makes it the first dependency and the first unsafe code of `nord-arm`, which needs a DECISIONS entry (W4-DOC). `native::available()` is a runtime probe whose answer is never persisted (D129); when it is false everything runs on T2, exactly.
* **Backend (W3-NINT, `native/backend.rs`).** `NativeBackend` wraps one `rt::Jit`. `compile` builds the IR with `codegen::build_function_report` and declines (the trace stays on the T2 executor, never an error) when the trace does not end in an exit, when its first uop is `Unsupported` (`Lowered::is_pointless`: native code would only leave at once), when Cranelift refuses the function or when the module is full (`CODE_CAP`); a full module whose traces were all released is reset (`Jit::free_all`; never earlier, `free_memory` leaks pages on Windows). `run` refuses while `bus.probing` is set (`EXIT_SLOW`, nothing applied), calls the code with `limit = cpu.insns + left`, and applies a static exit like `exec::finish` (`left -= done`, `bus.pc = last_pc`; the epilogue stored registers, flags, `insns`, `r15`). An `EXIT_GENERIC` return retires what native code counted, runs one `Cpu::step` on the `SysBus` (a fault stays in `cpu.fault`) and answers `EXIT_STEPPED`. `native::backend::attach(&mut SbState)` installs the backend when `cfg.native` is set and `available()`; a state that already has a backend is left alone (`Attach::AlreadyAttached`) and the cache of one without is flushed first, so no trace keeps an id of another backend. Otherwise the state keeps tier 2. The driver side (the compile call in `run/build.rs`, the entry in `run/chain.rs`) was already there; **no product code calls `attach` yet**, so `NS4_SB_NATIVE=1` runs native code only where the seam work package (W4-SEAM) installs the backend, and that seam must use `attach` (one wiring point).
* **Not native yet.** The multiplies `108..=111` and every other `Unsupported` uop: a trace leaves for the interpreter at the first of them (`EXIT_STEPPED`), the interpreter steps that one instruction and the driver continues from there (tier-1 slices until a trace is found, not the rest of the trace on tier 2). Chaining v2 (`link.rs` is the slot table only) and rebuilding a full module at a pass boundary (a full module declines new traces instead).
* **Differential results (W3-NINT, `native/difftest*.rs`, run with `--all-features`, deterministic seeds).**

| Suite | What is compared | Size and what it exercised |
|---|---|---|
| `difftest::native_equals_tier_2_and_the_interpreter_on_seeded_random_programs` | T3 against T2 against T0 through `run_sb_full`: whole `Snapshot`, instruction count, stop reason; `HOT` in {0, 1, 24}, budgets 1 to 400 | 60 programs, 659 native entries, 61 exits to the interpreter, 59 native traces, 4914 guest instructions, 50 distinct uop kinds in native traces; 0 differences |
| `difftest::every_budget_that_ends_inside_a_loop_agrees`, `until_and_stop_*`, `a_trace_that_starts_with_an_unsupported_uop_*` | the budget expiring at every position of a loop (1 to 60, `HOT` 0 and 1), `until`/`stop` in the page of a trace (I7 keeps it out of native code), a trace whose first uop is `Unsupported` (stays on T2) and one that leaves later (stepped) | 0 differences |
| `difftest_kinds` | T3 against T2 against T0 on counted loops built from the fused pairs and the multiplies | 40 programs and a 3 x 40 budget sweep; the fused kinds `CMP_GUARD_I`, `CMP_GUARD_R`, `TST_GUARD_I`, `MOV_PAIR`, `LDR_PAIR` and the multiplies `MUL`, `MULS`, `MLA`, `MLAS` (ids 108 to 111) the kinds are present in compiled native traces (the test fails when one is not); the multiplies never execute natively, a trace leaves for the interpreter at them and the exactness of that exit is what is compared; 194 native entries, 81 exits to the interpreter; 0 differences |
| `difftest_log::random_memory_instructions_equal_the_interpreter_on_the_log_bus` | one memory instruction (`Ldr`, `Str`, `Half`, `Double`, `Ldm`, `Stm` words) on a random state: `Cpu::step` on a `LogBus` against the backend on a `SysBus` over the same bytes; registers, flags, fault, memory, `bus.pc`, and the ordered access log `(kind, address, value, pc)` | 1500 cases: 455 completed natively (275 loads, 245 stores, 118 with two or more accesses, so the order was observable), 735 left for the interpreter (and the oracle's log really contains an access the fast path refuses), 310 not compiled; 0 differences |

The `Stepped` cases of the log suite (49 %) check only that nothing was logged and that the oracle's access really is one the fast path refuses; CPU, memory and log are compared on the 455 completed cases, memory on the stored words plus the whole world on one case in 16. The log is compared for single-instruction traces; multi-instruction traces are compared on the final state (and `bus.pc`) by the sweeps above. An armed idle-v2 watch bypasses native code (`run_trace`): `difftest::an_armed_watch_keeps_native_code_out_*`.

  Native code cannot log by itself: in a test build a `native::accesslog::Recorder` makes the memory lowerers append `(kind, guest address, stored value, pc)` after each fast-path access (`lower_mem/access.rs::record`, nothing in a product build) and `NativeCtl::new` hands the buffer over through `ctl.pad`. The mutants `894` (STM stores the highest register first) and `895` (STRD stores the high word first) leave the final memory equal and die only on the log (`difftest_log::wrong_store_order_*` and the suite below); `896` to `899` (backend: `bus.pc` after a static exit, the stepped fault, the loop limit, the probing refusal) die in the same suite (`difftest::every_w3_nint_mutant_is_killed`, which also runs the order check of `difftest_log.rs`).
* **Spike (W1-NCORE).** Two-trace ping-pong with `return_call_indirect`, executable-memory allocation and `Send` of the module on ubuntu, windows and macos CI (the `sb-native` tests run under `--all-features` on all three). The spike is written and checked with `cargo check`, not run locally on the other two systems; an unproven target keeps `available()` false. At the skeleton `rt::probe` answers false without touching executable memory.

## 9. Cost model (ASSUMED)

Method: rows are cycles per 1,000 guest instructions of the firmware static mix (a proxy for the dynamic mix); the measured baseline is the unit (`ns = 5.3 x cycles / 17`), so no clock frequency enters. The full row tables are in design note section 10. The predecode step was predicted 5x and measured 2.0x, so a bottom-up sum is not trusted until G2 and G3.

| Tier | cycles per instruction, best / likely / worst | against 17 (EMPIRICAL, PR 689) | M insns/s likely |
|---|---|---|---|
| T1 | 17 (least disturbed run) | 1.0x | 189 |
| T2 | 8.95 / 12.1 / 15.2 | 1.9x / 1.4x / 1.1x | 265 |
| T3 | 3.6 / 5.1 / 9.2 | 4.7x / 3.3x / 1.9x | 625 |

Heavy tick load in host cores (budget x ns / 1e6; under 1.0 fits in 1 ms; the instruction budget per ms is not measured, 200 k is ASSUMED and 300 k to 456 k is the bound): T2 likely 0.75 / 1.13 / 1.72 at 200 k / 300 k / 456 k; T3 likely 0.32 / 0.48 / 0.73, times 1.5 on a loaded host (0.48 / 0.72 / 1.10). Steady state at 24 kHz framing (3,384 executed instructions per tick): T1 0.43 core, T2 0.31, T3 0.13, each plus the fixed per-tick cost (45 to 48 us today at the 1 ms framing, VERIFIED arithmetic on EMPIRICAL data). Consequence: T2 alone does not hold every heavy tick under 1 ms at 300 k or more; T3 does in the likely case; idle v2 stage 1 is the first lever because it needs no tier.

## 10. Gates

Numbers use thread CPU time or deterministic counters. The A/B protocol is the repository's: 7 interleaved runs, one warm-up discarded, median [min..max], a gain counts only when the min..max ranges do not overlap, host `LoadPercentage` sampled before each run and valid below 25 %, otherwise reported as indicative (an unknown load is not below the limit; `arm-sb-ab` refuses to print a verdict above it). No work package runs a wall-clock benchmark; wall-clock runs happen at G0, G2 and G3 only, after the counters.

| Gate | When | Pass | On failure | Status |
|---|---|---|---|---|
| G0 counters | after W1-CNT and W1-IDLE; no tier needed | (a) `probe_executed / executed` per phase; (b) fixed tick cost = tick time minus executed instructions x 5.3 ns, per phase; (c) executed instructions per tick at the 24 kHz framing; (d) dynamic Thumb and plain-step share; (e) budget calibration if a delay-loop reference exists. If (a) >= 30 % in idle and key phases, idle v2 stage 1 is the first thing switched on; if (a) < 30 %, the fixed cost is elsewhere and W3-LOOP waits for a diagnosis; if (a) < 30 %, (b) < 10 us and the true budget <= 200 k, T2 and T3 are built but stay off; if (d) Thumb > 3 %, open a Thumb front end follow-up | tiers off by default; idle v2 only | not run |
| G1 exactness | blocks every other gate and every default-on decision | L0 >= 1 M words per family and L1 >= 2,000 programs locally with zero divergence; L2 identical at 100/150/200/300/456 k for T2 on, off, `hot = 0`, cap 3, idle v2 per tick (1,900 ticks); L3 clean over boot and 6 phases; L5 kill rate >= 95 % | an unexplained divergence not root-caused inside its package reverts that family to `GENERIC`; more than 3 reverted families, or one above 1 % of dynamic instructions, stops T2 and T3 (T1 plus idle v2 remain) | not run |
| G2 tier 2 | after W4-SEAM; counters first, then one A/B | coverage >= 85 % of guest instructions in traces and `GENERIC` <= 8 % on the load phase; >= 15 guest instructions per trace entry (T1: 7.8 per block); T1-slice share <= 15 %; A/B heavy ticks T2 >= 1.35x T1, ranges not overlapping | below 1.25x: T2 stays off by default (fallback and oracle only); 1.25x to 1.35x: stays off pending G3 | not run |
| G3 tier 3 | after G1 and the three-OS spike | exits (`Generic` plus slow memory) <= 1 % of dynamic instructions on the load phase; A/B T3 >= 2.5x T1 and >= 1.8x T2; heavy tick under 1 ms at 300 k in the least disturbed run; synchronous compile of the heavy region <= 50 ms or hidden by background mode; `Machine: Send` and the `available()` fallback tested | exits > 3 %, or < 2.0x T1, or spike failure on any CI OS without a clean cfg fallback: T3 stays off in releases; ARM is T1 + idle v2 + (T2 if G2 passed) with a decoupled queue | not run |
| G4 steady state | with the best enabled tier and idle v2 | steady tick thread CPU <= 10.4 us at the 24 kHz framing (0.25 core) and <= 25 us at the 1 ms framing (about 40 % of today's 63 to 72 us) | fail with every tier: ARM keeps the decoupled producer thread with a lead; the number goes to the SHARC verdict | not run |
| G5 system fit | with the SHARC track's current per-core numbers | ARM thread <= 0.5 core steady and <= 1.0 core in the heavy stretch at the calibrated budget; ARM + SHARC <= 16 - 2 cores (DAW headroom) | the combined figure decides whether exact real-time LLE is attempted; ARM never lifts a SHARC NO-GO | not run |
| Stop rule | after G3 | one design review; default-on stays blocked until D246 Gate 3 and the D22 `render_hash` re-baseline rules are met | | |

## 11. Work packages and ownership

Every file starts with `OWNER: <package>`; after S0 a file belongs to one package. Frozen files (`uop.rs`, `uop/{k,fused}.rs`, `config.rs`, `stats.rs`, `decode.rs`, `bus.rs`, `backend.rs`, `mod.rs`) change only by amendment. Waves are merge waves: wave 1 has 11 independent packages, wave 2 five, wave 3 three, wave 4 three. Nothing is pushed or merged by a work package. The bean tracks status.

| Package | Wave | Owns | Depends on |
|---|---|---|---|
| S0 | 0 | the skeleton: everything frozen above and a stub for every other file | none |
| W1-DP, W1-MEM | 1 | `lower_dp.rs`, `lower_mem.rs` | S0 |
| W1-FLOW | 1 | `trace.rs`, `lower_flow.rs` | S0 |
| W1-XALU, W1-XMEM | 1 | `exec_alu.rs`, `exec_mem.rs` | S0 |
| W1-CACHE | 1 | `cache.rs`, `hot.rs`, `stale.rs` | S0 |
| W1-IDLE | 1 | `idle.rs` | S0 |
| W1-VGEN | 1 | `testkit.rs`, `testkit/snapshot.rs`, `testgen.rs` | S0 |
| W1-CNT | 1 | `crates/nord-tools/src/bin/arm_sb_bench.rs` | S0 |
| W1-NCORE | 1 | `native/{mod,abi,codegen,emit,rt}.rs`, `mem/raw.rs` | S0 |
| W1-DOC | 1 | `docs/specs/arm0-superblocks.md`, the bean, one row of `docs/specs/README.md` | S0 |
| W2-XCORE | 2 | `exec.rs`, `exec_flow.rs` | W1-XALU, W1-XMEM |
| W2-DRV | 2 | `run.rs` | W1-FLOW, W1-DP, W1-MEM, W1-CACHE, W2-XCORE |
| W2-PEEP | 2 | `fuse.rs`, `pred.rs`, `flagopt.rs` | W1-FLOW, W2-XCORE |
| W2-NDP | 2 | `native/lower_dp.rs` | W1-NCORE, W1-XALU |
| W2-NMEM | 2 | `native/lower_mem.rs`, `native/lower_flow.rs` | W1-NCORE, W1-XMEM, W2-XCORE |
| W3-LOOP | 3 | `loopwatch.rs`, `loopshape.rs` (section 5.1; hunks in `exec_flow.rs`, `exec.rs`, `uop.rs`, `mutants.rs` registry) | W2-DRV, W1-IDLE |
| W3-VERIF | 3 | `difftest.rs`, `mutants.rs`, `shadow.rs`, `validate.rs` | W2-DRV, W2-XCORE, W2-PEEP, W1-VGEN |
| W3-NINT | 3 | `native/backend.rs`, `native/link.rs`, `native/difftest*.rs`, `native/accesslog.rs` | W2-NDP, W2-NMEM, W2-DRV |
| W4-SEAM | 4 | hunks of section 6 in `machine/{mod,fastrun,idle}.rs`, one line of `sb/run.rs` | W3-LOOP, W3-VERIF, W3-NINT, PR 689 and PR 687 merged or rebased over |
| W4-BENCH | 4 | `crates/nord-tools/src/bin/arm_sb_ab.rs` | W4-SEAM, W1-CNT |
| W4-DOC | 4 | `docs/research/arm0-sb-results.md`, hunks in `docs/{DECISIONS,ROADMAP,TECH_DEBT,ARCHITECTURE,LEGAL}.md` and `docs/specs/{README,arm0-runtime}.md`, the bean's checkboxes | W4-BENCH |

Cross-track merge points: mutant id blocks (section 7), DECISIONS numbers (the SHARC track plans D260; whichever track documents second takes the next free number after fetching origin and the two entries cross-link) and the `docs/specs/README.md` row (added by W1-DOC, updated only by W4-DOC). DECISIONS and ROADMAP are edited only in W4-DOC.

## 12. Provenance, policy and open items

| Item | Tag | Note |
|---|---|---|
| 17 thread cycles per instruction (5.3 ns), 124 to 129 M/s loaded | EMPIRICAL | PR 689 note, least disturbed and loaded median |
| 7.8 instructions per T1 block, 1.9 % plain `Cpu::step` instructions, 3.3 to 3.4 k instructions and 63 to 72 us per idle or key tick | EMPIRICAL | PR 689 note, [arm0-rust-runtime](../research/arm0-rust-runtime.md) |
| Fixed idle-tick cost 45 to 48 us | VERIFIED arithmetic | 63 to 66 us minus 3,384 x 5.3 ns |
| All tier 2 and tier 3 cycle rows, the 1.35 / 1.7 spreads, the trace length (about 25 guest instructions per entry), compile costs | ASSUMED | confirmed or replaced at G2 and G3 |
| The constants of section 3.3 | ASSUMED | G0 fixes them |
| Gate thresholds of section 10 | ASSUMED | decision thresholds, not measurements |
| Instruction budget per ms (200 k; bound 300 k to 456 k) | ASSUMED | G0 (e), follow-up F1 |
| `abi.rs` masks and offsets | VERIFIED when the tests pass | derived from `mem.rs` and `Cpu`, no firmware involved |

Policy:

* Translation happens in memory on the user's own image; nothing is persisted (D129), and no firmware bytes, hot addresses, firmware-derived tables or generated code enter the repository (D20, D128). The tests use synthetic in-memory code; real-firmware layers (L2, L3, the benchmark bins) are local only and skip cleanly when the image is absent. `tools/fw-derived-baseline.txt` does not change. W4-DOC records one DECISIONS entry with the same wording as the SHARC track (D245 and D250 defer translation; LEGAL section 3 says decompression is the only transformation).
* Default builds keep `nord-arm` free of dependencies and `unsafe`; both exist only behind `sb-native`.

Open items:

* **Long multiplies.** `MUL`, `MLA` and their S forms have kind ids 108..=111 (W2-MUL: `lower_mul.rs`, executor arm `exec_alu::exec_mul_with`, differential against `Cpu::step` in `lower_mul/diff.rs`). `UMULL`, `UMLAL`, `SMULL`, `SMLAL` (two result registers, flags from a 64-bit value) and the ARMv5E halfword multiplies stay `GENERIC`: they have no id and no executor arm; the four long multiplies run through the fast arm of `exec_flow/fast.rs` (section 4.3) instead of the interpreter, the halfword multiplies still through the interpreter. W2-NDP can lower the four 32-bit ids natively.
* **Framing conflict (R5, follow-up F10).** `nord-lle` runs `TICK_INSNS = 200_000` per 24 kHz tick (4.8 G virtual instructions per second, against an AM1705 bound of 0.3 to 0.456 G); both framings cannot be true, and every steady-state figure scales with the one chosen. G0 (c) and (e) measure it; the cost model is given at both.
* **Goldens (R12).** The L2 goldens are for OS v1.66 and one program; PR 687 (v1.68 layouts) may change them, so they are re-derived on T1 first.
* **Conflicts (R11).** PR 689 and PR 687 edit `machine/mod.rs`; PR 689 edits `fastrun.rs`. All new code is in new files and W4-SEAM is last.
* **Files over 400 lines (TD-22).** `cpu/predecode.rs`, `mem.rs`, `machine/fastrun.rs` are not split by this work unless separately agreed; new files stay under about 400 lines and a package may split its own file with `mod x;` declared inside it.
* **Risks and follow-ups.** R1 to R19 and F1 to F10 of the design note stand; the ones that decide a gate are R2 (every speed figure is a model), R4 (the idle-tick fixed cost is explained only by hypothesis), R7 (executable memory and unsafe on three OSes), R8 (page-granular device flags exit native code at 150 or more cycles; G3 caps it at 1 %), R10 (three implementations of one semantics) and R17 (a slow lowering or wrong fusion is found only at G1 and G2, because parallel packages run no benchmark).

## 13. Executor profile and host-work counters (PR 718)

Question: where does the tier-2 executor spend host instructions per guest instruction on a real boot slice, and which cuts are exact and worth their size? Method and result, deterministic counters only (no wall clock; the cloud host is noisy).

**Workload.** User image OS v1.68 (downloaded into the git-ignored `.reference/`, container cut at `0x79C330`, unpacked with `ns4 inspect --unpack`; no firmware byte is committed, D20, D128), a blank 256 KB EEPROM (0xFF) in place of the factory EEPROM, the boot of `arm-sb-bench`, the `load`, `idle`, `key1` phases on the idle-skipping tier-1 path, the eight-key chord, then whole ticks of 200,000 virtual instructions flat out (no idle skipping), each followed by the tick tail of `run_tick_idle` (low memory zeroed, timer interrupt through a nested tier-1 `call_preserving`, messages drained). Tool: `arm-sb-prof` (`crates/nord-tools/src/bin/arm_sb_prof.rs`); it drives `run_sb_full` because `Machine::run_tier` is not wired yet. `--check` runs T1 and T2 from one boot and fails unless state hash, message digest and instruction count agree (they do in every window below). Tests do not need the firmware: `arm-sb-prof - - -` runs a synthetic loop machine, and the executor changes are covered by the L0/L1 suites of `difftest.rs`, `testgen` and the suites named in section 4.3.

**Counter.** Host instructions (`Ir`) from `valgrind --tool=callgrind --instr-atstart=no`; the tool switches instrumentation on only around `measured_window` (`ARM_SB_PROF_CG=1`), so the 516 M-instruction boot is not counted. Same guest work in every column (the state digests are equal). The executor counter is the inclusive `Ir` of `exec::run_sb` (the trace executor with the `GENERIC` fast arms and the interpreter calls it makes), the window counter is everything the window runs (driver, trace builds, tier-1 slices, hooks, interrupt tail).

Window A: 4 ticks of 200,000 after 2 warm-up ticks, 814,869 guest instructions, 424,890 of them in traces (52.1 %), 307,668 in tier-1 slices, digest `c5c4d55f3c5ea1a3`.

| Step | `run_sb` Ir | against base | window Ir | against base |
|---|---|---|---|---|
| base (main at PR 708) | 38,419,543 | | 101,927,412 | |
| R1 flat `match u.kind`, arms inline, `shift` inlined | 26,576,591 | -30.8 % | 90,125,081 | -11.6 % |
| R2 `sub`/`add` flag formulas without the 64-bit widening, then fast arms for the `GENERIC` classes | 23,405,431 | -39.1 % | 86,059,861 | -15.6 % |
| R3 slice-walking loop (no index, no spill) | 22,798,019 | -40.7 % | 85,449,843 | -16.2 % |
| R4 fast arms called from the loop (no `exec_flow` call, no `Step`) | 21,758,374 | -43.4 % | 84,449,277 | -17.1 % |
| T1 (`Machine::run`), same window, for reference | | | 75,093,101 | -26.3 % |

Per guest instruction run in a trace: 90.4 Ir (base) to 51.2 Ir (final) in the executor. The final binary is the one measured below; an earlier R4 build that skipped the stale check after a fast `GENERIC` arm was 19,000 Ir lower and is not kept (it hid mutant 502 of `flagopt/effect.rs`: with `stale_code` non-empty a trace must leave at every `GENERIC`, see `a_generic_run_by_a_fast_arm_leaves_through_its_early_exit_when_code_is_stale`).

| Window | Guest insns | base `run_sb` | final `run_sb` | base window | final window | T1 window | State digest T1 = T2 |
|---|---|---|---|---|---|---|---|
| A, 4 ticks x 200,000 | 814,869 | 38,419,543 | 21,758,374 (-43.4 %) | 101,927,412 | 84,449,277 (-17.1 %) | 75,093,101 | `c5c4d55f3c5ea1a3` |
| B, 96 ticks x 8,333 (24 kHz framing, 24 warm-up) | 862,520 | 34,001,617 | 20,857,621 (-38.7 %) | 127,572,722 | 114,165,321 (-10.5 %) | not run | `8fbe1a21d7ac404a` |
| C, 16 ticks x 200,000 (4 warm-up) | 3,212,083 | 221,637,865 | 124,865,433 (-43.7 %) | 440,057,569 | 338,121,230 (-23.2 %) | 325,652,574 | `12076d7c2f91cdbf` |

**What the profile showed** (8 ticks, 1,617,118 guest insns, 1,059,286 in traces; counters of `arm-sb-prof --features sb-prof`):

| Item | Value |
|---|---|
| uops dispatched per trace guest instruction | 1.066 (fused uops 1.94 % of dispatches) |
| top kinds by dispatch | `PRED` 12.2 %, `GUARD` 9.9 %, `mov` and `orr` with a shifted register 5.6 % and 5.3 %, `MOV_REG` 5.5 %, `MOV_IMM` 5.0 %, `CMP_IMM` 4.1 %, `GENERIC_END` 3.7 %; generic ids with a shift-by-immediate operand (form 1) about 28 % of all dispatches; memory uops about 4 % |
| adjacent pairs | none above 2.8 % of dispatches (`MOV_REG MOV_REG` 2.83 %, `orrs PRED` 2.19 %, `PRED orrs` 2.14 %): no pair is worth a superinstruction (kind id, validator row, effect row, native fallback, mutants, differential tests) on this workload |
| trace entries and exits | 79,974 entries, 13.25 guest insns per entry (G2 asks 15); exits `Direct` 38,319, `Dynamic` 41,588 (52 %: every one a `GENERIC_END` ender), `Indirect` 67, `Stale` 0, `LoopBack` 0 |
| trace length | uops per trace: 10 traces <= 4, 14 <= 8, 56 <= 16, 43 <= 24, 76 <= 32, 28 <= 48, 3 <= 64, 1 <= 128 (entries concentrate in <= 16 and 25 to 32 uops) |
| `GENERIC*` words run by the interpreter | before the fast arms 68,436 executions (6.1 % of dispatches): long multiplies 24,041, `ldm {.., pc}` 33,522 (19,651 AL, 13,871 conditional), conditional `bl` 6,813, `clz` 4,060, `bx` and `b` with a condition 356; each cost 190 to 290 host instructions in the interpreter (`arm_ldm` walks all 16 list bits and decodes the word again); after: 356 |
| dispatch cost | about 12 host instructions per uop for the jump-table dispatch and the loop step (31 % of `run_sb` self cost), 96 per trace entry and exit (prologue, `pack_flags`, `unpack_flags`, exit target, return) |

**Stop rule.** Rounds R3 (-2.6 % of the executor counter) and R4 (-4.6 %) are each under 5 %, so the work stops here. What is left in the executor is the dispatch itself (about 12 Ir per uop) and the entry and exit cost (about 96 Ir per trace), both a floor for a switch interpreter in safe Rust; further cuts need fewer, fatter uops (no pair above 2.8 %) or longer traces.

**No new kind id was allocated**, so the kind table, `validate.rs`, the effect model of `flagopt/effect.rs` and the native routing are unchanged: the fast arms sit behind the existing `GENERIC` and `GENERIC_END` ids, and the native lowerers keep returning `Unsupported` for both. The mutation sites `670..=684` and the suites of `exec_flow/fast.rs` are the differential tests of the new arms: `fast_arms_equal_the_interpreter` (3,000 words of the four classes on random and edge states through `lowered_vs_step`), a budget sweep that ends at every instruction of a program holding every class (`a_budget_that_ends_at_every_instruction_of_the_fast_classes_equals_the_interpreter`), and the mutation kill test.

**Where the rest of the window goes (outside the executor, not changed here).** In window C the tier-2 stack is at 338.1 M Ir against 325.7 M for T1, so on this workload tier 2 is not yet ahead of tier 1 in host instructions; the executor is 36.9 % of the window and no longer the main cost:

| Cost in window C (final) | Ir | Share | Owner |
|---|---|---|---|
| `chain::enter` inclusive (executor included) | 152.0 M | 45.0 % | arm-seam (`sb/run/`) |
| `Machine::run_hook` (a SipHash lookup per hooked-page pc) | 48.0 M | 14.2 % | machine hooks (same cost in T1: 47.7 M) |
| plain `Cpu::step` for code on hooked pages (`exec_arm`, `arm_dp`) | about 40 M | about 12 % | hooks; never traced by design |
| tier-1 slices (`run_cached`) | 26.8 M | 7.9 % | driver (`slice`, hotness) |
| `chain::resolve` + `build_flipped` + `relayout` + `build_at` | 28.0 M | 8.3 % | driver, builder |

Follow-ups for the owners of those files: (1) replace the SipHash map behind `run_hook` by a per-page flag or an FxHash table (about 14 % of the window in every tier, bit-exact by construction); (2) the 52 % `Dynamic` exits end a trace at every function return: `ldm {.., pc}` as an inlined return (a `GUARD_REG_EQ`-style exit with the return address checked) would lengthen traces and remove the re-dispatch; (3) `build_flipped` and `relayout` cost 14 M in a 16-tick window (re-layout after 64 entries): measure whether the flip pays for itself; (4) `SbStats::guest_generic` is never incremented by the executor (the tool derives the interpreter share from `sb-prof` instead).

Provenance: counters are VERIFIED measurements (`valgrind --tool=callgrind` 3.22, one run each, the Ir count is exact and reproducible) on the stated workload; the 5 % stop threshold is the task's. The workload uses a blank EEPROM, so absolute shares may differ on a factory EEPROM; the executor ratios (Ir per trace instruction) do not depend on it.
