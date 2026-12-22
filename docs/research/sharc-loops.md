# SHARC arithmetic loops on the simulator (and a probe harness for the oracle)

Checked: 2026-11-12; SIMD and branch-in-body probes added 2026-11-29; cycle cost, nested loops and other conditions added 2026-11-30.
Sources: CCES 2.12.1 ADSP-21489 simulator (full licence), probes in `docs/research/sharc-seq/`; PRM rev 2.4 4-53..4-59.
Question: where is the condition of `DO ... UNTIL cond` evaluated, and how many passes does a loop run, for bodies of 1 to 6 instructions?

## Method (reusable for the other sequencer probes)

* `gen_loops_probe.py <dir> [loops|entry]` writes an assembly function `_probe(out)` with one loop per case; the body decrements R0 once per pass, so the final R0 is the number of passes. Each case stores R0 by absolute address twice after the loop (`dm(_out+i) = r0`), the second store one instruction later, so an instruction that did not execute shows up as an unwritten word. The C wrapper (`loops.c`) zero-initialises `out`.
* Build `cc21k -proc ADSP-21489 -si-revision any -g -O0 -o loops.dxe loops.asm loops.c`, run in the CCES simulator, Memory Browser > Dump Memory of `_out` (`elfsyms` gives the address) -> `loops_measured.txt`.
* `dxe2fixture.py` cuts the probe function (short-word parcels) out of the .dxe into `loops_fixture.txt`; `crates/nord-sharc/src/core/probe_fixture.rs` loads it into a `Core`, runs from the entry to the exit address and returns the output array. **The model therefore executes exactly the machine code the simulator ran**, and `loops_measured.rs` compares the arrays word by word. Unsupported instructions show up as faults.
* Conditions that never become true loop forever: `eq`, `ge`, `gt` start at K = 4 (a smaller start can pass the true state before the first sample); the first run hung on `ge`, N = 2, K = 0.

## Findings

* The existing model (condition sampled after the instruction at body index `(N - 4) mod N`, then three more instructions, leaving after the last body instruction) matched **all** counter-loop cases (`LCE`, 189) and all arithmetic-loop cases where the condition becomes true during the loop (`eq`, `lt`, `le`, every body length and flag-setting position, and `ne`, `ge`, `gt` for bodies of 2, 4, 5, 6 instructions).
* New, for bodies of **1 or 3 instructions** (the lengths where the sample of the previous pass is the `DO` instruction itself): a condition that already holds when the loop is entered ends it after three body instructions: a one instruction body runs three passes, a three instruction body one pass (the old model gave four and two). The flag-setting instruction position does not matter because the flags sampled are those from before the loop.
* New: after a **one instruction** loop that ended this way the instruction that follows the loop is **not executed** (its store left the initial zero while the second store ran). Modelled with `LoopFrame::skip_after`.

## SIMD loops and jumps in the body (2026-11-29)

Probes `gen_loops_probe.py <dir> simd|branch` (same harness; fixtures `simd_loops_fixture.txt`, `branch_fixture.txt`, dumps `*_measured.txt`, case lists `simd_loops_cases.txt`, `branch_cases.txt`; checks in `loops_measured.rs`).

* **SIMD (`PEYEN`) loops, VERIFIED:** 300 cases (`ne/lt/le` with PEy's counter `S0` at K-3, K, K+3, `eq` with K; bodies of 1 to 5 instructions, every flag position, K 4 and 6). The loop ends when **both** elements satisfy the condition, and the model (`cond && cond_for(true, cond)`) matches every word (R0, S0, trailing stores). `eq` with different counters never ends (not probed).
* **Jump to the next instruction inside the body (`branch` probe, 440 cases, and `trace` probe, 60 cases):** all match (`loops_measured.rs`). A jump at body index `1 <= q <= n - 3` is identical to no jump. The two restricted positions end the loop early when the jump executes while the termination condition holds:

| Jump position | Effect with the condition true at the jump | Cases that needed it |
|---|---|---|
| `q = 0` (first after `DO`) | the loop ends at once: nothing more of the body runs, the instruction after the loop does not execute | 102 branch cases |
| `q = n - 2` (assembler warning ea2019), loop not already leaving | the loop ends after the last body instruction of this pass, one pass earlier than without the jump; the instruction after the loop runs | 24 branch cases (counter at `n - 3`) |

  The trace probe (`gen_loops_probe.py <dir> trace`, `trace_cases.txt`, `trace_measured.txt`: every other body instruction is `modify(i<j>, m5)`, I0..I5 stored after the loop) shows which body instructions run. Its machine code is not committed, so `loops_measured.rs` assembles the same loop shapes by hand.
  * This is a **rule fitted to the measurements**, not a fetch-level pipeline model (`core/arith_jump.rs`). An earlier note here said that the simulator also skips the instruction after the loop for `q = n - 2`: the data does not show that.
  * ASSUMED: at `q = n - 2` the last body instruction still runs when the jump decides the exit. No measured case can tell (it is a NOP there). A probe with a counter at `n - 1` and a condition that first holds just before the jump would.
  * Only the measured shape is matched: unconditional, non-delayed direct `JUMP` to the following instruction, no `(LA)`/`(CI)`. A jump as the **last** body instruction was not probed (`q <= n - 2` in every case).

Firmware check (2026-11-29): the linear sweep of the five DSP images finds no plausible `DO ... UNTIL <cond>` other than `LCE` loops (the hits are data decoded as instructions, with offsets in the millions; the only real one is the SY1SY2 boot-kernel `DO ... UNTIL EQ`, `sharc-leftovers.md`). The jump rules (bean `ns4-cafu`) therefore have no known firmware use; and the owner's local run with them (2026-12-22, OS v1.66 DSP images, `sharc-run`, 5,000,000 steps per image and core, base `fa69994f9` against `109905593`) gave identical output in 8 of 8 runs. That run covers start-up and idle only, no audio passes or interrupts ([PR 1176](https://github.com/ymatrix1/nd-matrix-1/pull/1176#issuecomment-7959920265)).

## Cycle cost, nested loops and other conditions (2026-11-30, bean ns4-gowd)

Probe `gen_loopcost_probe.py <dir> loops|nest|cond|lcenot|sfnot [--plus] [--only S --tag T]`; fixtures `loopcost_*_fixture.txt` (21489) and `loopcost21_*` (21571, built `cc21k -proc ADSP-21571`, run `sim_run.py --target 21571 --exit _probe_exit`), dumps `*_measured.txt`, case names `loopcost_*_names.json`; checks `crates/nord-sharc/src/core/loopcost_measured.rs` (9 tests). Each case is `EMUCLK`, one loop, 2 NOPs, `EMUCLK`; it stores the cycle difference and the pass counters, and the whole list runs twice (cold, warm). 450 cases on the 21489, 387 on the 21571 (the 54-case `until-lt-outer` nest is described below). A case run on the 21571 takes one 140 s start-up per variant; **the 21571 `Run(wait)` has no timeout, so a hanging probe must be killed from outside** (and variants kept small).

**1. First-run cost: none.** Cold and warm (second run of the same code) are identical in every word of every case on both simulators (counter loops N = 1, 2, 3, 4, 8 x body 1 to 6, `DO UNTIL eq/lt`, nests, conditions): no loop-specific instruction-fetch or buffer penalty. (The 21571 branch-target-buffer penalty applies to jumps and calls, `sharc-stall-probes.md`.)

**2. Loop entry cost (simulator minus model, cycles).** The model has 1 cycle per instruction (`timer.rs`); both simulators add a cost per loop *entry* (not per pass):

| | 21489 | 21571 (SHARC+) |
|---|---|---|
| `DO UNTIL` (every body 1..6, position, condition `eq`/`lt`) | **+2** (55 cases) | **+10** (55 cases) |
| `LCNTR` loop, N passes x body B | table below | **+11 when N x B < 12, else 0** (all 30) |

21489 `LCNTR` extra cycles (rows N = 1, 2, 3, 4, 8; columns B = 1..6):

| N \ B | 1 | 2 | 3 | 4 | 5 | 6 |
|---|---|---|---|---|---|---|
| 1 | 4 | 3 | 3 | 1 | 1 | 1 |
| 2, 3 | 4 | 1 | 0 | 1 | 1 | 1 |
| 4, 8 | 1 | 1 | 0 | 1 | 1 | 1 |

(a loop that runs once or twice with a body of one instruction is the expensive case, 4; a body of 3 costs nothing extra.) The pass counts equal the model in all 85 cases on both targets.

**3. Nested loops.** Two levels (90 cases: outer 2 or 3 passes, inner 1, 2 or 4 passes, inner body 1 to 3, 0 to 2 instructions before and 1 to 3 after the inner loop) and three levels (20): **pass counts equal the model on both simulators**; the inner count is reloaded by its own `LCNTR` instruction every outer pass, so each inner entry pays the single-loop cost again. On the 21571 every nest total is a multiple of 11 (11 per short-loop entry, e.g. outer 2 x inner 1 x body 1 = 2 x 11 + 11 = 33); on the 21489 the table above applies per entry, plus 0 or 1 cycles depending on the instructions after the inner loop (`NEST2_21489` in the test). **Shared last instruction: unreachable.** `cc21k` rejects two `DO UNTIL`/`LCNTR` loops with one end address (ea2018, also `do (pc, n)`), so the case cannot be assembled; the firmware's own loops never share an end either (checked by the linear sweep of the DSP images).
Mixed nests (counter outer + `DO UNTIL lt` inner, and the reverse):

* counter outer, arithmetic inner loop of **one** instruction (4 of 24 cases, 21489 only): the simulator runs one outer pass fewer, because the instruction after a one-instruction loop is skipped and that is the outer loop's last instruction; the model runs all passes (pinned). The 21571 agrees with the model on all 48 cases.
* **arithmetic outer loop around a counter loop (21489): the simulator terminates (outer passes K + 2 whatever the body), the model does not** when the outer check instruction is the inner `DO` (`arith_loop_step` examines only the innermost loop, so the outer condition is never sampled), and ends two passes late when it is not. The rule is not isolated (the sample point depends on the fetch pipeline across the inner loop), no firmware loop has this shape, so the model is unchanged and the case is pinned (`model hangs`). On the 21571 the same 54-case probe (`--only until-lt-outer`) did not finish before it was killed (25 min), so it is listed as unreachable there.

**4. Loop conditions beyond AZ/AN.**

| Condition | Result |
|---|---|
| `AV`, `NOT AV`, `AC`, `NOT AC` (72 cases per target: two start states, bodies 1..5, setter first or last) | **pass counts equal the model on both simulators** (VERIFIED, 144 cases); cost +2 (+3 in 4 cases) on the 21489, +10 (+11) on the 21571 |
| `FLAG0_IN`, `FLAG3_IN` and `NOT` (set through `FLAGS` writes inside the body; `FLAG1`/`FLAG2` once) | **differ on both**: the 21489 reads an undriven input flag as high, the model has pin level 0 (24 of 60 flag cases are one to two passes off), the 21571 differs in another pattern (28 of 60, up to 5 passes). The default pin level is a board property; the model keeps 0. Pinned (`FLAG_SF_PASS_DELTA_*`). |
| `SF` (bit FIFO, `BITDEP` 8 bits per pass) | 21489: **always true** (the loop ends at the first sample, the OQ37 artefact; the model runs 3 to 4 passes more in all 9 cases). 21571: **equals the model** (9 `SF` and 3 `NOT SF` cases), so the FIFO rule `wrp >= 32` holds on SHARC+. |
| `NOT SF` | **halts the 21489 simulator** before the first pass (variant `sfnot`, no output written; the 21571 runs it). |
| `LCE` / `NOT LCE` as arithmetic conditions (21489 only: the 21571 assembler rejects them) | the simulator ends both forms alike; 6 of 12 cases differ from the model (pinned). No firmware use. |
| `BM` | the same condition code as `SF` on the ADSP-214xx, not a separate case. |

Not changed in the model: loop timing is the cycle-cost design decision of bean ns4-f8ya (the tables above are its input), and the three functional differences (pin default, 21489 `SF`, arithmetic outer loops) have no firmware use; they stay pinned in `loopcost_measured.rs` so a change shows up.

## Implications

* `arith_loop.rs` provenance is now VERIFIED for these cases; `refresh_check` unchanged, `exec_do_until` samples the condition at entry for bodies of 1 and 3 instructions.
* The probe harness is the pattern for the next sequencer probes (stack operations, cycle counts, interrupts): build the probe as a C-callable assembly function, run it on the simulator, commit fixture and dump, assert on a `Core`.

## Follow-ups

* Not measured (low priority: the firmware has no non-`LCE` arithmetic loop outside the SY1SY2 boot kernel, see the firmware check above): a jump as the last body instruction, conditional, delayed or backward jumps and calls in the body, the `q = n - 2` question above, `MV`/`MS`/`SV`/`SZ`/`TF` as loop conditions, the fetch-level rule for an arithmetic outer loop around an inner loop. (Cycle cost, nested loops and the other conditions: section above.)
* Stacks (PUSH/POP, PCSTK, LADDR), cycle counts and interrupts: next probes on the same harness.
