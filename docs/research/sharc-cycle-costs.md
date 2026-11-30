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

The second pass of every case equals the first: no first-run or cache effect here (no instruction cache involved in these short runs).

## Implications

* The model's core clock (`EMUCLK`, `TCOUNT`, timer interrupts, the pass scheduler) counts instructions, so code with many branches runs faster in model cycles than on the simulator. The reference for audio parity is cycle budget per pass (`TPERIOD`-style stopwatch in the FX start-up, ISR spacing): the effect scales with the branch density of the firmware.
* This is VERIFIED against the CCES simulator only. That the 21489 simulator is cycle-accurate for these costs, and that the 21571 (SHARC+) has the same costs, are ASSUMED (the SHARC+ simulator was not run for this probe).
* Not changed: closing this gap is a design decision (a cost table in the interpreter, JIT and AOT, with a speed cost). Bean `ns4-f8ya`.

## Follow-ups

* Probe the other stalls: more `PM`/`DM` block conflicts, `SDRAM`/external accesses, IOP register accesses, multi-cycle moves, `IDLE`, the instruction cache, and the same table on the 21571 simulator.

Update 2026-11-30: the remaining stall categories, the 21571 table (cold and warm) and the second-pass warm costs are in [sharc-stall-probes](sharc-stall-probes.md); the replay is `KNOWN_21489` / `KNOWN_21571` in `cycle_measured.rs` (the 21571 `jump next`, `call/rts` and loop costs are larger than the 21489 ones above).
