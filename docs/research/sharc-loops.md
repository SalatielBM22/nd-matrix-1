# SHARC arithmetic loops on the simulator (and a probe harness for the oracle)

Checked: 2026-11-12; SIMD and branch-in-body probes added 2026-11-29.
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
* **Jump to the next instruction inside the body (`branch` probe, 440 cases):** every case with the jump at body index `1 <= q <= n - 3` matches. Two groups differ (126 cases, pinned by `model_differs_from_the_simulator_for_a_jump_first_or_last_in_the_loop_body`): `q = n - 2` (the assembler warns ea2019: no branch in the last two instructions of a loop) and `q = 0` (the jump is the first instruction after `DO`). There the simulator does not execute the instruction after the loop, and for `q = 0` with a condition already true at loop entry it does not execute the body instruction the jump lands on. A trace probe (`gen_loops_probe.py <dir> trace`, `trace_cases.txt`, `trace_measured.txt`: every other body instruction is `modify(i<j>, m5)`, I0..I5 stored after the loop) shows which body instructions run. With the jump at `q = 0` and the condition true when the jump executes (entry-true `ne`, or the last `lt` pass), nothing after the jump in the body runs, the loop ends and the first instruction after it is skipped; with the condition becoming true later the loop ends one pass early (`lt`: 5 passes, nojump 6). Jumps at `1 <= q <= n - 3` are identical to no jump. A first model try (exit when a taken jump at body index 0 sees the condition true) did not change the 126 pinned cases (a jump to the next instruction is not seen as taken), and the real cause is probably the pipeline flush re-evaluating the loop-end decision, which needs a fetch-level model.

Firmware check (2026-11-29): the linear sweep of the five DSP images finds no plausible `DO ... UNTIL <cond>` other than `LCE` loops (the hits are data decoded as instructions, with offsets in the millions; the only real one is the SY1SY2 boot-kernel `DO ... UNTIL EQ`, `sharc-leftovers.md`). The difference is therefore dormant and the model is left unchanged (bean `ns4-cafu`).

## Implications

* `arith_loop.rs` provenance is now VERIFIED for these cases; `refresh_check` unchanged, `exec_do_until` samples the condition at entry for bodies of 1 and 3 instructions.
* The probe harness is the pattern for the next sequencer probes (stack operations, cycle counts, interrupts): build the probe as a C-callable assembly function, run it on the simulator, commit fixture and dump, assert on a `Core`.

## Follow-ups

* Not measured (low priority: the firmware has no non-`LCE` arithmetic loop outside the SY1SY2 boot kernel, see the firmware check above): conditional or backward jumps and calls in the body, loops with conditions on flags other than AZ/AN, nested loops, the first-run cycle cost.
* Stacks (PUSH/POP, PCSTK, LADDR), cycle counts and interrupts: next probes on the same harness.
