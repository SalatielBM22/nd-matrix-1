# Cycle model against ADI's documented routine cycle counts

Checked: 2026-12-01.
Sources: CCES 2.12.1 (`SHARC/lib/src/libdsp_src/*.asm` headers and the same sources built with `cc21k`, read only, nothing copied), CCES ADSP-21489 simulator through `docs/research/sharc-seq/sim_run.py`, `docs/research/sharc-seq/libdsp_cycles/` (our own C and assembly probe sources), check `crates/nord-sharc/src/core/libdsp_cycles_measured.rs`. Bean `ns4-vhdf`.
Question: does the CCES 2.12.1 simulator reproduce the cycle counts ADI prints in the libdsp headers, and how far is the model (1 cycle per instruction, `timer.rs`) from both on routines with real instruction mixes?

## Method

1. `libdsp_cycles/t_simd.c` and `t_nosimd.c` call seven library routines twice each between two `EMUCLK` reads (`r = emuclk; call; r' = emuclk`), N = 100 elements, 16 taps, 2 biquad sections, 64-point FFT, inputs all zero (timing does not depend on the data). `t_nosimd.c` is built with `-no-simd`, which selects the non-SIMD library variants (`vecsmlt_nonSIMD`, `biquad_vec_nonSIMD`) that ADI documents. Build: `cc21k -proc ADSP-21489 -si-revision any -O -g -o libdsp_cycles.dxe main.c t_simd.doj t_nosimd.doj t_entry.s`.
2. Simulator: `python sim_run.py libdsp_cycles.dxe --count 14 --out _out` runs `main`. Pass 1 is cold (instruction fetch, branch target buffer), pass 2 warm.
3. Model: `t_entry.s` is a stub that sets `I7`/`I6`, `M5`..`M7`, `M13`..`M15` as the C runtime does and makes the calls with the same `CJUMP` delay-slot sequence the compiler emits (`dm(i7,m7)=r2; dm(i7,m7)=.ret-1`). `dxe2fixture.py ... --entry <_probe_entry> --exit <_probe_exit> --out <_out> 14` cuts the code and data of the same `.dxe` into a fixture. The fixture holds ADI machine code, so it stays in the git-ignored `.reference/libdsp_cycles_fixture.txt` (D20, D128); the Rust test checks the model column only when that file (or `NS4_LIBDSP_FIXTURE`) exists. The sim and documented columns are constants in the test, so CI still checks them against each other and against ADI's formulas.

## Findings (cycles of one call, including its own `EMUCLK` read)

| Routine (N = 100) | ADI header | Simulator cold | Simulator warm | Model | Model vs warm |
|---|---|---|---|---|---|
| `vecsaddf` pm/pm, SIMD (`37 + N`) | 137 | 143 | 136 | 129 | -5.1 % |
| `vecvmltf` pm,pm to dm, SIMD (`40 + 2 * (N / 2)`) | 140 | 148 | 140 | 132 | -5.7 % |
| `firf` 16 taps (`91 + nc + ns * (13 + nc)`) | 1228 | 1253 | 1232 | 1175 | -4.6 % |
| `cfft` 64 points, SIMD | 1158 | 1152 | 1139 | 1112 | -2.4 % |
| `vecdotf`, SIMD | none printed | 143 | 143 | 132 | -7.7 % |
| `vecsmltf` pm, no-simd (`26 + 2 * N`) | 226 | 226 | 226 | 221 | -2.2 % |
| `biquad` 2 sections, no-simd (`46 + N * (5 + 5 * taps)`) | 1546 | 1567 | 1550 | 1543 | -0.5 % |

* The warm simulator count is within 4 cycles of ADI's figure on five of six routines with a documented count (0.3 % at most) and 19 cycles (1.6 %) below it on the 64-point FFT. The simulator therefore reproduces ADI's published numbers; this is the consistency check the bean asked for. It says nothing about silicon: the headers state "Measured for an ADSP-21469 using version 3.3.4.11 of the ADSP-214xx Family Simulator" and exclude anomaly workarounds.
* The cold pass costs 0 to 21 cycles more than the warm pass (7, 8, 21, 13, 0, 0, 17 in table order). Not investigated further.
* The model is 0.5 to 7.7 % below the simulator on every routine. The loops of these routines are `LCNTR` loops with `DM`/`PM` dual accesses, which is the kind of instruction the pinned `KNOWN_21489` differences name (one extra cycle on a `PM` read, two on a dual read, one on a one-instruction loop, plus the call and return branches). The routines are 2.2 to 7.7 % low except `biquad` (0.5 %). No instruction-level attribution was done: the mapping from the instruction mix to the deficit is a reading, not a measurement.
* The model runs the library code unchanged (the same `.dxe` bytes) and all seven routines finish and return to the stub. Results were not compared (inputs are zero), so a functional difference is not excluded.

## Implications

* The simulator can be used as the cycle reference: its counts agree with ADI's own for routines that ADI documents.
* For `ns4-f8ya`: a fixed table of per-instruction extra costs (PM read +1, dual read +2, loop of 1 +1, branches 4 / 2) is the lever for the remaining gap on DSP kernels; that it would close it is untested. The 1 cycle per instruction model is within 8 % of the simulator on kernels of this kind, so the pass-time error from straight vector code is small next to the branch-heavy firmware code measured in [sharc-cycle-costs](sharc-cycle-costs.md).
* Default model timing unchanged (design decision, bean `ns4-f8ya`); an opt-in cost table exists since 2026-12-04, see below. The pinned numbers in `libdsp_cycles_measured.rs` change with the default.

## Follow-ups

* Hardware figures: nothing here confirms silicon timing. Only a probe on the keyboard hardware could.
* A `memcpy`-style copy and the `iir` / `fir` (non-`f`) routines have no documented count in the headers; add them if the cost table is built.
* Attribute the model's deficit per instruction (trace the model's PC against the simulator's pipeline samples) before building a cost table.

## Update 2026-12-04: the opt-in cost table against these routines (bean `ns4-f8ya`)

The model with `Core::cycle_costs` on (`cycle_costs.rs`, [sharc-cycle-costs](sharc-cycle-costs.md) section "steady-state costs"), same fixture, warm pass:

| Routine | Simulator warm | Model | Model + costs | Gap before | Gap after |
|---|---|---|---|---|---|
| `vecsaddf` | 136 | 129 | 131 | -5.1 % | -3.7 % |
| `vecvmltf` | 140 | 132 | 134 | -5.7 % | -4.3 % |
| `firf` | 1232 | 1175 | 1177 | -4.6 % | -4.5 % |
| `cfft` | 1139 | 1112 | 1114 | -2.4 % | -2.2 % |
| `vecdotf` | 143 | 132 | 134 | -7.7 % | -6.3 % |
| `vecsmltf` | 226 | 221 | 223 | -2.2 % | -1.3 % |
| `biquad` | 1550 | 1543 | 1545 | -0.5 % | -0.3 % |

* The "PM read +1, dual read +2" lever proposed above **does not close the gap and is wrong as stated**: those extras are a memory-block conflict (`DM` and `PM` in one block); libdsp keeps them in two blocks, so charging them per instruction overshot `firf` by 752 cycles and `biquad` by 1,002. Only the branch costs (call, return, jump) reach these routines, +2 cycles each.
* Charging the `LCNTR` +1 cells of [sharc-loops](sharc-loops.md) gives `firf` 1228 (-0.3 %) and `cfft` 1134 (-0.4 %) but `biquad` 1646 (+6.2 %): the loop-entry +1 depends on the context of the loop. Not charged.
* The unexplained remainder (`firf` 55 cycles, `vecdotf` 9, `vecvmltf` 6, `vecsaddf` 5, `cfft` 25) sits at the loop entries of the kernels; attribution needs the simulator's per-cycle trace of these routines (the 21489 simulator has no pipeline interface, `sharc-stall-probes.md`), or the probe variants listed in the follow-ups of the cost note.
* How to rebuild the fixture: `cc21k -proc ADSP-21489 -si-revision any -O -g -c t_simd.c` (and `-no-simd -c t_nosimd.c`), link with `main.c t_entry.s`, then `dxe2fixture.py libdsp_cycles.dxe .reference/libdsp_cycles_fixture.txt --code 124300 125a83 --data b2000 c02c4 --entry 12446a --exit 12448f --out b2322 14` (addresses of this build: `_probe_entry` 0x12446a, `_probe_exit` 0x12448f, `_out` 0xb2322).
