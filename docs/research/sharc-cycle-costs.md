# SHARC instruction cycle costs on the simulator (EMUCLK probe)

Checked: 2026-11-29.
Sources: CCES 2.12.1 ADSP-21489 simulator (full licence), `docs/research/sharc-seq/gen_cycle_probe.py`, `cycle_fixture.txt`, `cycle_measured.txt`, `cycle_names.json`; check `crates/nord-sharc/src/core/cycle_measured.rs`.
Question: does the model's cycle count (1 cycle per instruction plus interrupt stalls, `timer.rs`) match the simulator for branches, loops and memory reads?

## Method

14 short sequences, each between two `EMUCLK` reads, run twice in one probe. The stored word is the difference (it includes the 1 cycle of the second `EMUCLK` read). The model runs the same machine code through `Fixture`.

## Findings (cycles of the sequence, without the read)

| Sequence | Simulator | Model | Difference |
|---|---|---|---|
| 1 NOP, 4 NOPs, `COMP` then 3 NOPs, `DM` read x2, `LCNTR` loop of 3 (4 passes) | 1, 4, 5, 2, 13 | same | none |
| `JUMP` + `NOP` (non-delayed) | 5 | 2 | non-delayed jump = 4 cycles |
| `JUMP (DB)` + 2 delay NOPs + `NOP` | 5 | 4 | delayed jump = 2 cycles |
| `COMP`, taken `IF EQ JUMP` | 8 | 4 | taken conditional = 4 + 1 flag stall |
| `COMP`, not taken `IF NE JUMP` | 6 | 5 | not taken = 1 + 1 flag stall |
| `CALL` + `RTS` + `JUMP` + `NOP` | 13 | 4 | each non-delayed branch = 4 |
| `CALL (DB)` + `RTS (DB)` with delay slots | 13 | 8 | |
| `LCNTR` 4, loop of 1 | 6 | 5 | 1-instruction loop +1 |
| `PM` data read | 2 | 1 | +1 (instruction fetch conflict) |
| `DM` + `PM` dual read | 3 | 1 | +2 |

## Implications

* The model's core clock (`EMUCLK`, `TCOUNT`, timer interrupts, the pass scheduler) counts instructions, so code with many branches runs faster in model cycles than on the simulator. The reference for audio parity is cycle budget per pass (`TPERIOD`-style stopwatch in the FX start-up, ISR spacing): the effect scales with the branch density of the firmware.
* This is VERIFIED against the CCES simulator only. That the 21489 simulator is cycle-accurate for these costs, and that the 21571 (SHARC+) has the same costs, are ASSUMED (the SHARC+ simulator was not run for this probe).
* Not changed: closing this gap is a design decision (a cost table in the interpreter, JIT and AOT, with a speed cost). Bean `ns4-f8ya`.

## Follow-ups

* Probe the other stalls: more `PM`/`DM` block conflicts, `SDRAM`/external accesses, IOP register accesses, multi-cycle moves, `IDLE`, the instruction cache, and the same table on the 21571 simulator.

Update 2026-11-30: the remaining stall categories, the 21571 table (cold and warm) and the second-pass warm costs are in [sharc-stall-probes](sharc-stall-probes.md); the replay is `KNOWN_21489` / `KNOWN_21571` in `cycle_measured.rs` (the 21571 `jump next`, `call/rts` and loop costs are larger than the 21489 ones above).

Update 2026-12-01: ADI's documented routine counts, the 2.12.1 simulator and the model side by side for seven libdsp routines (vector add and multiply, dot product, FIR, biquad, 64-point FFT) are in [cces-cycle-model-check](cces-cycle-model-check.md). The simulator's warm counts match the printed figures within 4 cycles (0.3 %) except the FFT (1.6 %); the model is 0.5 to 7.7 % below the simulator on them.

| Routine (N = 100) | ADI header | Simulator warm | Model |
|---|---|---|---|
| `vecsaddf` pm/pm | 137 | 136 | 129 |
| `vecvmltf` | 140 | 140 | 132 |
| `firf` 16 taps | 1228 | 1232 | 1175 |
| `cfft` 64 | 1158 | 1139 | 1112 |
| `vecdotf` | none | 143 | 132 |
| `vecsmltf` no-simd | 226 | 226 | 221 |
| `biquad` 2 sections no-simd | 1546 | 1550 | 1543 |

## Update 2026-12-04: steady-state costs and the opt-in cost model (bean `ns4-f8ya`)

Checked: 2026-12-04. Sources: CCES 2.12.1 ADSP-21489 simulator and ADSP-21571 cycle-accurate simulator, our own probe `docs/research/sharc-seq/gen_cost_probe.py` (`--skip-hangs` on the 21489), dumps `cost_steady_measured.txt` / `cost_steady21_measured.txt`, fixtures `cost_steady_fixture.txt` / `cost_steady21_fixture.txt`, table script `cost_steady_table.py`; checks `crates/nord-sharc/src/core/cost_steady_measured.rs`, `cycle_costs.rs`, `cycle_measured.rs`, `libdsp_cycles_measured.rs`. The 21571 numbers are simulator counts, not silicon.
Question: which per-instruction extras explain the model's 0.5 to 7.7 % deficit on the libdsp routines, and which are clear enough to model?

### Method

`gen_cost_probe.py` runs 33 loop bodies in `lcntr` loops of N = 8 and N = 40, cold and warm; the cost per iteration is `(c40 - c8) / 32`. This isolates the steady-state cost of an instruction class from the one-off set-up that the single-sequence probes of the first section include. The 21489 simulator never returns for six shapes (a one-instruction `DM` read or write loop, a two-instruction `NOP` loop, four ALU instructions, four SIMD dual reads, a one-instruction SIMD `PM` read: `HANGS_21489` in the generator); the 21571 runs them.

### Findings (cycles per iteration, warm, = cold unless noted)

| Body | Instr. | 21489 | 21571 | Model |
|---|---|---|---|---|
| `nop`, ALU, `DM` read (x4) | 1 each | 1.00 | 1.00 (loops of 1: see entry cost) | 1 |
| `PM` read, `PM` write | 1 | 1.00 (cold set-up +5, once) | 1.00 | 1 |
| `DM` + `PM` dual read, both addresses in one block (also with ALU, FMUL+FADD) | 1 | **2.00** | **2.00** (x4: 8.00) | 1 |
| the same with `DM` and `PM` in two blocks (`_scr` 0xb2011, `_pscr` 0xc0000) | 1 | **1.00** | **1.00** (x4: 4.00) | 1 |
| conditional ALU / `DM` read after `NOP` or `COMP` | 2 | 2.00 | 2.00 | 2 |
| `COMP` + not-taken `IF NE JUMP` + target | 3 | 4.00 (flag stall +1) | 3.00 | 3 |
| `COMP` + taken `IF EQ JUMP` over a `NOP` | 3 | 3.50 | 5.00 | 3 |
| `COMP` + taken `IF EQ JUMP (DB)` | 5 | 7.00 | 5.00 | 5 |
| `CALL` + `JUMP` + `RTS` + `NOP` inside the loop | 4 | 4.72 | 23.00 | 4 |
| `CALL (DB)` / `RTS (DB)` with 4 slot `NOP`s + `JUMP` | 8 | 13.00 | 21.00 | 8 |
| SIMD dual read + ALU (`PEYEN`) | 1 | 2.00 | 1.81 (N = 8 pays the loop-entry cost) | 1 |

Reading:

* **The "dual read +2 / PM read +1" of the first section is a memory-block conflict, not a bus cost.** A `DM` + `PM` access to the same block costs one extra cycle on every execution (both simulators, every iteration); in two blocks it costs nothing. The `PM` read of the first section (+1 on pass 1 only) collides with the instruction fetch of the same block, which is cached on pass 2. Every earlier probe addressed one scratch array, so it always saw the conflict. libdsp keeps its `DM` and `PM` buffers in different blocks: charging every dual read made `firf` and `biquad` 752 and 1,002 cycles too slow in the model, which is how this was found.
* **Branches inside a hardware loop are nearly free on the 21489 but not on the 21571.** `cat jump inside loop` (first probe set) costs the same as the model on the 21489 (14), the in-loop `CALL`/`RTS`/`JUMP` loop costs 4.72 instead of 13 for 4 instructions outside a loop, and a jump out of the loop pays the full +3 (`cat jump loop abort`). On the 21571 a jump inside a loop costs 40 against 14. The delayed `CALL`/`RTS` pair keeps its +5 in a loop on the 21489, so the loop discount is not a general rule: **ASSUMED** only for a plain jump to an address inside the running loop, the one case with a pinned probe.
* **Loop entry** costs are in [sharc-loops](sharc-loops.md) (21489 `LCNTR` table by passes and body, `DO UNTIL` +2; 21571 `LCNTR` +11 when passes x body < 12, `DO UNTIL` +10). The 21571 table reproduces here: the loops of one instruction run at 0.66 to 0.81 per iteration because N = 8 pays the +11 and N = 40 does not.
* **The +1 cells of the 21489 `LCNTR` table are context dependent.** Charging them closes `firf` (1228 against 1232) but makes `biquad` 6 % too slow (1646 against 1550), because the same loop shape costs 1 after the probe's `EMUCLK` read and 0 inside the biquad kernel. They are therefore not charged; the cells of 3 and 4 (a loop that runs once or twice over 1 to 3 instructions) are.

### The model's cost table

Opt-in, `Core::cycle_costs` (`cycle_costs.rs`, D278), interpreter only. Extra cycles over the 1 the model counts:

| Class | 21489 | 21571 warm | Tag |
|---|---|---|---|
| taken `JUMP` | +3 (delayed +1); +0 to an address inside the running loop | +2 (delayed +0) | 21489 VERIFIED; the in-loop rule ASSUMED beyond the probe; 21571 VERIFIED warm |
| `CALL` | +3 (delayed +1) | +6 (delayed +5) | 21489 VERIFIED; 21571 sum VERIFIED, split ASSUMED |
| `RTS`, `RTI` | +3 (delayed +1) | +9 (delayed +6) | as `CALL` |
| `DM` + `PM` in one instruction, same block | +1 | +1 | VERIFIED on both; the 64 K-word block size ASSUMED |
| `LCNTR` entry | 1 pass: +4 (body 1), +3 (2, 3); 2 to 3 passes, body 1: +4 | +11 if passes x body < 12 | VERIFIED in the probe context |
| `DO UNTIL` entry | +2 | +10 | VERIFIED in the probe context |

Not modelled (pinned in `COSTED_21489` / `COSTED_21571`): the cold pass (BTB, instruction fetch), the flag stall after `COMP` (+1, only before a conditional jump), the `LCNTR` +1 cells, `MODE2` write (+1 / +5), DAG register load before a use (+2 / +4), IOP and L2 accesses (+3 to +9), `FLAGS`, `ASTAT` and system register reads, jumps inside a loop on the 21571 (+26 per entry), in-loop `CALL`/`RTS` on the 21489 (a 4.72 against the 13 the table would give).

Result on the seven libdsp routines (warm, N = 100, cycles; [cces-cycle-model-check](cces-cycle-model-check.md)):

| Routine | Simulator | Model | Model + costs | Gap before | Gap after |
|---|---|---|---|---|---|
| `vecsaddf` | 136 | 129 | 131 | -5.1 % | -3.7 % |
| `vecvmltf` | 140 | 132 | 134 | -5.7 % | -4.3 % |
| `firf` | 1232 | 1175 | 1177 | -4.6 % | -4.5 % |
| `cfft` | 1139 | 1112 | 1114 | -2.4 % | -2.2 % |
| `vecdotf` | 143 | 132 | 134 | -7.7 % | -6.3 % |
| `vecsmltf` | 226 | 221 | 223 | -2.2 % | -1.3 % |
| `biquad` | 1550 | 1543 | 1545 | -0.5 % | -0.3 % |

The costs close only 2 cycles per routine (the call and return branches of the stub and the routine's own call and return); **most of the deficit stays unexplained**: `firf` 55 cycles (1 per outer pass of 49), `vecdotf` 9, `vecvmltf` 6, `vecsaddf` 5. The `LCNTR` +1 cells would explain `firf` but not `biquad`, so the cause is a context effect of the loop entry that the single-loop probe does not isolate.

## Context probes (2026-12-04, ADSP-21489)

`gen_ctx_probe.py` (groups `ent`, `br`, `blk`, `nest`), dumps `ctx_*_{fixture,measured,names}`, checks `ctx_costs_measured.rs`. Warm pass, extra = simulator minus the costs-off model.

| Question | Result |
|---|---|
| Loop-entry +1 context effect | +1 per entry in **every** probed context (after ALU, DM read, DAG load, nops; followed by anything; ALU or DM body; n = 2, 3, 4). Two back-to-back loops +2; an inner loop re-entered by k outer passes +k. So the +1 is not context dependent for these shapes; why `biquad` overshoots with it stays open. |
| Branches inside loops | loop control alone +4; loop call/rts +6 (only +2 over the control); delayed call/rts +11; forward jump +2, delayed +7. Straight code: call/rts +9, jump +3, delayed jump +1. In-loop costs are not the straight-line ones. |
| Flag stall | A taken conditional jump right after a flag setter pays +1 more than with a nop gap (comp 4 against 3; multiply 5); a gap of 1 or 2 nops costs the same. Not-taken after `add`: +1. Conditional compute and DM read after `comp`: +0. |
| Dual-read block size | The conflict holds for every PM offset probed (0x10 to 0xA000 words from the DM scratch), so the block is at least 0xA000 words; the model's 64 K-word block is consistent, the boundary is not found. |

None of these changed the cost table: the table stays as D278 pinned it, and `cycle_costs` remains opt-in. The 21571 context runs did not finish (no measured dump), so the SHARC+ column is not checked.

## Follow-ups (2026-12-04)

* Model the loop-entry +1 per entry and the flag stall, then re-run libdsp (the +1 closes `firf` and overshoots `biquad`).
* Fix the in-loop call, return and jump costs (loop call/rts +6 against 9 straight).
* Find the dual-read block boundary (PM addresses beyond 0xA000 words from the DM scratch).
* Run the 21571 context probes (`--plus`, one 140 s start-up).
* Tier support: JIT, uop and AOT fall back to the interpreter when `cycle_costs` is on (guards in `jit.rs`, `aot_hot/run.rs`, `uop/drive`); native charging in those tiers is not done.
