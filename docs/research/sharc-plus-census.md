# Census diff on the ADSP-21571 (SHARC+) simulator: model against simulator

Checked: 2026-11-29 (probe runs and fixes the same day). Sources: CCES 2.12.1 ADSP-21571 cycle-accurate simulator (`sim_batch.py --target 21571`, headless), probe `gen_census_probe.py --plus`, the five DSP images of firmware v1.66 (`tools/ns4_dsp_images.py`), model `sharc_census_run` (`Core::sharc_plus`).
Question: after the 21489 census closed (D156, [sharc-census-diff](sharc-census-diff.md)), does `crates/nord-sharc` execute every distinct firmware instruction like the SHARC+ simulator? FX, PNO and ORG run on SHARC+ ([sharc-plus](sharc-plus.md)). OQ37.

## Method
Same census as the 21489 run: 8,287 distinct firmware instructions, 6 random core states each, seed 1 = **49,722 cases** (identical case list to the 21489 run). Probe built with `cc21k -proc ADSP-21571 -si-revision any -g -O0` (`--plus`, restart loop); fixture from `dxe2fixture.py`, same addresses as the committed `census21_fixture.txt` (`_slot 1c0c20`, `_st 9047c`, `_res 904e7`, `_scr 90552`, `_done 9047b`). 14 simulator shards (`--jobs 14`), one 140 s C-runtime start-up each, then the cases; 60 s per-case watchdog. The model side runs as a SHARC+ core: `census_diff.py` now prepends a `plus` line to the model's case file for `--target 21571` (`--plus-model` forces it for other targets).

| Run | Result |
|---|---|
| Smoke, `--sample 50 --jobs 2` (300 cases) | 4 m 30 s; model with 21489 masks 300 of 300 differ; model with SHARC+ masks 6 of 300 differ (one shape) |
| Full, 49,722 cases, `--jobs 14` | **simulator finished in about 18 min** (last shard log line at 1,098 s plus the 140 s start-up), 49,722 of 49,722 case lines, no `HALT`, no watchdog timeout, no shard restart needed |
| Model with the 21489 masks (same sim output) | 49,722 of 49,722 differ, every case, 4,675 shapes: ASTATy, STKYx and STKYy dumps differ (the known masks of [sharc-plus](sharc-plus.md)) |
| **Model with the SHARC+ masks** | **320 of 49,722 differ, 88 instruction shapes** |

## Result: 320 differing cases, 7 groups
Classified from `sim.txt` / `model.txt` by the differing registers (script in the session notes); counts sum to 320.

| # | Group | Cases | Shapes | What differs | Known from 21489? |
|---|---|---|---|---|---|
| 1 | Multiplier + ALU + two memory accesses (`f12=f2*f4, f8=f8+f12, r1=dm(i4,m2), r5=pm(i10,m10)` and 37 more) | 219 | 38 | simulator changes ASTATx bits 6..9 (`MN MV MU MI`, 109 to 114 cases per bit), ASTATy 6..9 (36 to 43), STKYx 7..9 (5, 5, 14) and STKYy 7..9 (2, 4, 5); the model leaves them alone | **yes, but reversed**: 21489 fix #10 (VERIFIED on 21489) says this form leaves them alone; SHARC+ updates them like multiplier-only |
| 2 | Float multiply with NaN operands (`f10=f5*f10`, `f2=f13*f0`, `f12=f0*f4, dm(i6,m4)=r2` ...) | 32 | 31 | result register is `FFFFFFFF` in the simulator, `7FFFFFFF` in the model; flags equal. In the 5 cases read by hand an operand was a NaN (`7FFFFFFF`, `FFFF0000`, `7FC00000`) | new |
| 3 | `modify` of I7 (`i7=modify(i7,m3)`, `i7=modify(i6,m4)`, with and without a parallel ALU op) | 31 | 8 | simulator sets STKYx bit 17 (22 cases) and STKYy bit 17 (18); the I7 value itself equals the model | new |
| 4 | MR read in SIMD (`r0=mr0f`, `r1=mr1f`, `r4=MRF+r1*r3(ssf)` and 4 more) | 13 | 7 | twin register differs (`s0`: `FFFFFFFE` against `00000000`; `s4` one bit), two ASTATy bits | new (21489 census had only the MR2F artefact) |
| 5 | Reads from an address the model does not hold (`r6=dm(0x183,i7)`, address `0x907DD`) | 12 | 1 | simulator returns `EEEEEEEE` (fill of unmapped or uninitialised C-runtime memory), the model `0` | probe artefact, not a core difference |
| 6 | Conditional shifter immediate (`if eq r0 = lshift r12 by 0x100`, `if eq r0 = fext r12 by 0:4`) | 7 | 2 | `LSHIFT BY 0x100` gives `0` in the simulator (12-bit count, shift by 256), the model shifts by 0 (8-bit count, 21489 rule); `FEXT` leaves `r0` unchanged in the simulator although `EQ` holds (AZ = 1), the model writes the field; ASTAT bits 11..13 differ | **yes, reversed**: the 21489 rule (8-bit signed count) is VERIFIED for the 21489 only |
| 7 | `stkyx=dm(#) (LW)` | 6 | 1 | STKYx (bits 0..1, 5..9, 17..20) and STKYy (0, 2, 5, 7, 9, 18) differ after the long-word load | 21489 had the same shape fixed (partner register); SHARC+ masks on the pair not applied |

## Resolution of the 320 cases (2026-11-29, same day)
Two probe runs on the 21571 simulator (`plus_probe_gen1.py`: 1,820 cases in 630 s; `plus_probe_gen2.py`: 1,444 cases in 470 s, each after the 140 s start-up) pinned each group. The model now matches the simulator on all 295 non-artefact census cases (`plus_census_cases.txt`) and on 719 probe cases (`plus_probe_cases.txt`); the replay file is a **sample** of the 3,264 probe cases (rule below); the 25 others are harness artefacts, left out of the census list by `census_diff.py` from now on.

| # | Group | Cases | Cause | Probe evidence | Status |
|---|---|---|---|---|---|
| 1 | Multiplier + ALU + two memory accesses | 219 | SHARC+ does not restore MN MV MU MI and STKY 6..9 after the multiplier+ALU compute of the dual-memory form (21489 does) | 219 census cases change from differing to equal with the single gate `!sharc_plus` in `dualmove.rs`, ASTATx/y and STKYx/y included | **fixed**, VERIFIED |
| 2 | Float multiply, NaN operands | 32 | both operands NaN: result is the all-ones NaN, negative if either operand is negative (21489: sign of x) | 13 x 13 special-value pairs, scalar and SIMD (344 cases): all 38 mismatches are x positive NaN, y negative NaN; one NaN operand and all other pairs already equal | **fixed** (interpreter), VERIFIED |
| 3 | `modify` of I7 | 31 | with CBUFEN irrelevant and `L = 0` on I7 or I15, a step of 0 or more ending at or above `B + L`, or a negative step ending below `B`, sets CB7S (bit 17) / CB15S (bit 18); STKYx **and** STKYy get the bit (also for `L > 0`); the flag belongs to the destination register of `Id = MODIFY(Is, ..)` | 298 `MODIFY` cases over I3, I6, I7, I11, I15 with L 0 and 16, steps -32..32, 12 `dm(Ii, M1)` with CBUFEN: I3, I6, I11 never set it, `i4 = modify(i7, m4)` does not, `i7 = modify(i6, m4)` does | **fixed** (sticky bits), VERIFIED; the interrupt `CB7I`/`CB15I` for `L = 0` is ASSUMED not latched (not probed) |
| 4 | MR read in SIMD | 13 | harness artefact: the loader writes only PEx's MR registers, PEy's MR keeps the previous case's value (`FFFFFFFE` in S0 twice in a row with no MR write between) | `MRF = 0` in SIMD first, then `r0 = mr0f`: 12 of 12 equal the model | artefact, excluded by `census_diff.mr_twin_artefact` |
| 5 | `r6 = dm(0x183, i7)` | 12 | harness artefact: address 0x907DD is past the 512-word scratch table; the simulator returns the C runtime's `EEEEEEEE` fill | same instruction with I7 moved into the table: 4 of 4 equal; out of the table: 4 of 4 differ the same way | artefact, excluded by `census_diff.out_of_table` |
| 6 | Conditional shifter immediate | 7 | (a) LSHIFT / ASHIFT count: the signed low byte, except that a positive low byte with a high nibble set (`0x100`, `0x201`) shifts by 32 or more (result 0; `0x1FF` is still -1); (b) a plain `0x02` word with **bit 22 set** (the firmware's `IF EQ R0 = FEXT R12 BY 0:4`) writes nothing and leaves SZ SV SS alone | (a) 704 `LSHIFT`/`ASHIFT` cases, 16 high nibbles x 11 low bytes x 2 states: 0 differ; (b) 320 cases, bits 26..22 of the word 0..31: the 160 odd ones are no-ops, bits 26..23 do not matter | **fixed**, VERIFIED (for LSHIFT, ASHIFT and FEXT) |
| 7 | `stkyx = dm(a) (LW)` | 6 | on SHARC+ ASTATx/y and STKYx/y take the word at `a & !1` and, in SIMD mode, the x/y twin takes the next word, for LW and plain loads alike (21489: both words go into the named register, the last wins) | 64 cases: 4 registers x LW or not x 4 addresses x scalar or SIMD: 0 differ | **fixed**, VERIFIED (loads; stores not probed) |

Replay sample: `plus_probe_cases.txt` keeps 719 of the 3,264 cases (gen1 1,820 + gen2 1,444), chosen by `plus_probe_select.py` (committed; `uv run pytest tools/tests/test_census_artefacts.py` regenerates gen1 and gen2 and checks that the cases file comes back byte for byte). The measured file needs the simulator and the committed copy is the one that ran: it equals the simulator lines compacted against each run's own scratch table (checked 2026-11-30 against the 2026-11-29 `sim.txt` files). Per group: `nan` every third case plus three hand-picked (175, 247, 338); `mod` every second; `modmem`, `lw`, `mrtwin` all; `addr` the 4 in-table cases; `shiftA` high nibbles 0, 1, 2, 8, 15 (220 of 704); `shiftB` word bits 26..22 in 0, 1, 22, 23 (40 of 320); `shiftC` every fourth case except the 20 known-open FEXT/FDEP/OR FDEP length-0 cases at position 60 or 63 (100 of 420); the gen1 `shift` sweep (1,082) is superseded by gen2 and not replayed. The sample therefore excludes the known-open cases below on purpose.

Boundary of the empty circular buffer (group 3): no probe lands the new index exactly on `B + L` for `L = 0` (gen1 uses `B` = 0 or `I - 16` with steps 0, +-1, +-4, +-32). The model treats `new == B` as over for a step of zero or more and as inside for a negative step; both equality cases are ASSUMED and pinned by `length_zero_boundary_cases_follow_the_model_rule`. The immediate form `Id = MODIFY(Is, imm)` with `Id != Is` shares `modify_to` with the register form (probed) and is ASSUMED, pinned by `immediate_modify_to_another_register_flags_the_destination`. Both need a CCES probe with `B = I + step` and with `src != dst` in the immediate form (follow-up 6).

Left open by the probes (all outside the firmware): FEXT / FDEP / OR FDEP with length 0 and position 60 or 63 set SZ in the simulator and not in the model (20 of 420 `shiftC` cases; the result register is equal, the census has none of them); `ROT` and the other shifter immediates were not swept for the new count rule (the `ROT` count is cyclic, the 8-bit and the new rule agree); stores to ASTAT / STKY in SIMD mode; the CB interrupt latch for `L = 0`; the JIT, AOT and uop engines have only the 21489 rules for the five new SHARC+ behaviours, so on a `sharc_plus` core they now run the interpreter (guard of 2026-11-30, bean `ns4-nide`).

The mask differences that dominated the smoke run (STKYx, STKYy, ASTATy) are all gone once the SHARC+ masks of [sharc-plus](sharc-plus.md) are applied: **no remaining case differs in ASTATy/STKYx/STKYy for a mask reason** (groups 1, 3, 7 touch those registers through new behaviour, not through the write masks).

## Which differences can reach firmware
Checked 2026-12-04 (bean `ns4-ibvi`). Static count: `python docs/research/sharc-seq/census_freq.py IMG --plus --sites DIR` over the same 65,343 tiled occurrences (8,970 distinct) of the six core sections of FX, PNO and ORG (SY1SY2 and SMP are ADSP-21489 and not part of this census); the 88 keys are in `plus_census_shapes.txt` (ADI text, immediates as `#`, group per the table above). An **exact** shape is the key itself; the **rule class** of a group is every firmware instruction the SHARC+ rule can reach (group 1: a multiplier compute plus another compute with a DM and a PM access; group 3: `I7`/`I15 = MODIFY`; group 6: `LSHIFT`/`ASHIFT`/`FEXT` with an immediate; group 7: `STKYx/y = DM(..)`). Dynamic count: `NS4_SITE_HITS` (interpreter only, which is what every `sharc_plus` core runs since the 2026-11-30 guard) over the class and exact sites, merged per core by the largest count per site (`census_site_hits.py`).

Sections: the FX core 1 and core 2 sections and the ORG core 1, ORG core 2 and PNO core 2 sections are copies of one code block each (same counts, same pcs), so "occurrences" below count each copy; **distinct code is FX (16 group-1 sites), PNO core 1 (49) and the shared ORG/PNO core 2 block (5)**.

| # | Group | Shapes | In the images | Executed in a run | Exact occurrences (FX / PNO core 1 / ORG+PNO core 2 block, per copy) | Class occurrences | Class sites that ran |
|---|---|---|---|---|---|---|---|
| 1 | Multiplier + ALU + two memory accesses | 38 | 38 | **12** | 16 / 49 / 5 | 96 (= exact) | **22 of 49 on PNO core 1** |
| 2 | Float multiply, NaN operands | 31 | 31 | 5 | 48 / 35 / 21 | 13,818 (not counted dynamically) | exact: 3 of 35 (PNO core 1), 9 of 21 (shared block) |
| 3 | `I7 = MODIFY` | 8 | 8 | 2 | 25 / 8 / 15 | 132 | 3 or 4 of 24 or 25 (FX), 2 of 8 (PNO core 1), 0 of 25 (shared block) |
| 4 | MR read in SIMD (harness artefact) | 7 | 5 | 1 | 0 / 1 / 8 | 79 | 7 of 7 on PNO core 1 (the `MR1F` sequence of D156, ASTAT not affected) |
| 5 | `r6 = dm(0x183, i7)` (harness artefact) | 1 | 1 | 1 | 0 / 0 / 4 | 0 | 1 of 4 |
| 6 | Conditional shifter immediate | 2 | 2 | 0 | 0 / 0 / 1 + 1 | 877 (immediate forms) | 42 of 263 (shared block), 2 of 20 (PNO core 1), 0 of 34 (FX); **0 of the 174 `LSHIFT`/`ASHIFT` immediates have the changed count form** |
| 7 | `STKYx = DM (LW)` | 1 | **0** | 0 | 0 | 3 (plain loads, shared block) | 0 of 1 |
| | **Total** | **88** | **85** | **21** | | | |

Classification of the 88 shapes: **3 never in the images** (group 4: `r4 = MRF + r1*r3 (ssf)` and `MRF = MRF + r1*r2 (ssf)`; group 7: `STKYx = DM (LW)`), **64 in the images and never executed** by any run below (group 1: 26, group 2: 26, group 3: 6, group 4: 4, group 6: 2), **21 executed in a real pass** (group 1: 12, group 2: 5, group 3: 2, group 4: 1, group 5: 1).

Runs behind the dynamic column (binaries built from this branch, `NS4_SITE_HITS` set to the sites of the core; all exit 0):

| Core | Run | Passes | Group sites that ran |
|---|---|---|---|
| PNO core 1 | `sharc-pass` with the boot script `pno_core1.script` | 1,500 | 62 sites of the list ran; group 1: 22 sites, **1,208 executions per pass**, group 2: 3 sites (47 per pass), group 3: 2 sites (1.7 per pass), group 4: 1 site (once per pass) |
| PNO core 1 | `sharc-sys --pno`, same script | 316 | same 62 sites, same 22 group-1 sites |
| PNO core 1, 2 and ORG core 1, 2 | `lle_engine_run` per chip (ARM0 boot, boot log, volume, three notes, 24,000 ticks), one core loaded | n/a (24,000 ARM ticks) | PNO core 1: same 62 sites; core 2 and ORG: 132 sites each |
| PNO core 2, ORG core 2 | `sharc-sys` with `pno_core2.script` / `org_core2.script` | 416 | 131 sites (the shared block) |
| FX core 1, core 2 | `sharc-fxlive`, boot script, 3,000 passes (2,500 lead) | 3,000 | 5 and 4 sites: only group 3 (`I7 = MODIFY(I7, M3/M5)`, 3 to 4 sites) and one group-2 class site ran |

Findings:
* **Group 1 is the only group whose firmware use is large and on the audio path.** All 38 shapes occur (96 occurrences), 22 of the 49 PNO core 1 occurrences run on every pass (1,208 executions per pass; 25.9 million in the 24,000-tick engine run). Before the fix the model restored MN MV MU MI and STKY 6..9 after those instructions and the simulator does not. Whether later code reads those bits was not traced, so an audible effect of the old behaviour is neither shown nor excluded; the interpreter now matches the simulator.
* Group 2 (NaN operands) is reached by 5 shapes (PNO core 1: 3 sites, shared block: 9 sites per copy). Whether an operand is a NaN is data, not counted here; the 195,309 and 1,008,023 executions are upper bounds.
* Group 3 runs in FX (3 to 4 sites) and PNO core 1 (2 sites). The flag only differs when `L7 = 0` (or `L15 = 0`); the register content was not recorded.
* Group 6 is dead in the executed code: no firmware `LSHIFT`/`ASHIFT` immediate has a positive low byte with bits 8..11 set (0 of 174 distinct), and the two exact conditional `LSHIFT`/`FEXT` sites of the shared block did not run (416 passes plus the engine runs). Group 7 has no `STKYx/y = DM (LW)` in any image; the 3 plain `STKYx/y = DM` loads of the shared block did not run.
* Groups 4 and 5 are harness artefacts and need no model change; the PNO `MR1F` sequence runs every pass and matches (D156).
* **Not covered:** FX ran only its idle pass (no stage installed by the boot script, OQ38), so the 16 FX group-1 sites and the FX Mod 1/Mod 2 forms are unmeasured; the shared ORG/PNO core 2 block ran with no keys, so its 5 group-1 sites and the conditional shifter sites did not run; ORG core 1 was run only by the engine (idle); no recalled program drives the passes (the engine run is silent: host peak 0, no `.ns4p` loaded). The "never executed" classes mean "not executed by these runs", not "unreachable".

Model status for the executed shapes: the interpreter of a `sharc_plus` core matches the simulator on all 295 non-artefact census cases (`census_regress.rs`), so for the 21 executed shapes the model already equals the simulator. The JIT, AOT and uop engines do not carry the rules and run the interpreter on `sharc_plus` cores (guard of 2026-11-30). The port (bean `ns4-nide`) therefore needs group 1 first (22 sites, every PNO core 1 pass), then group 3 (I7 flags, 5 sites in FX and PNO core 1); groups 2 (NaN sign, data dependent), 6 and 7 are not reached by a pass run so far.

## Implications
* The 21489 verification does not carry over to SHARC+ for group 1 and group 6: on FX, PNO and ORG the dual-memory multiplier-plus-ALU form updates MN MV MU MI and STKY bits 7..9, and `LSHIFT`/`ASHIFT` immediates with a positive low byte and bits 8..11 set shift by 32 or more. The model now has the SHARC+ behaviour for both; the groups were found by random states, so the firmware sites that execute them were sized on 2026-12-04 (below): group 1 runs 22 sites per PNO core 1 pass, group 6 and 7 do not run.
* The PNO bank routine `0x122620` and the 40-case routine runs of [sharc-routine-diff](sharc-routine-diff.md) stayed bit-exact because they do not use these forms with flags that later code reads.
* Groups 2, 3 and 4 are single-bit or NaN-payload differences; nothing here shows a wrong audio sample. No audio output is claimed to change, and none was measured.
* Model changes (all gated on `Core::sharc_plus`, so the 21489 rules and their fixtures are untouched): `dualmove.rs`, `float_mul.rs` (`mul_plus`), `dag.rs` + `dag_modes.rs` (CB7S/CB15S with `L = 0`, `modify_to`), `moves.rs` (system-register loads), `shifter.rs` (`shift_imm_params_for`, bit 22). `shifter.rs` was split into `shifter/mod.rs` (immediate forms) and `shifter/unit.rs` (the datapath) on 2026-11-30, behaviour identical.

## Follow-ups
0. Done 2026-11-29: items 2 to 4 below for groups 1 to 7, see the table above.
1. (done 2026-12-04, bean `ns4-ibvi`) `census_freq.py --plus` over the 88 shapes and `NS4_SITE_HITS` over the sites, see "Which differences can reach firmware". Open from it: FX stage passes and keys on the shared ORG/PNO core 2 block, so the 16 + 5 + 5 unexecuted group-1 sites and the group 3 `L = 0` case are run with a recalled program.
2. (done) probes and gated fixes. 3. (done) group 5 and 4 excluded in `census_diff.py`. 4. (done) `plus_census_*.txt` and `plus_probe_*.txt` replayed by `census_regress.rs`.
5. (done 2026-12-05, bean `ns4-nide`) The SHARC+ rules in the JIT, AOT and uop engines, the guard dropped: see "Engines" below.
6. Probe the open points of the resolution section (CB boundary `new == B` and the immediate `MODIFY` with `Id != Is`, FEXT/FDEP len 0 with position >= 56, ASTAT/STKY stores in SIMD, CB interrupt with `L = 0`) before the CCES trial ends.

## Engines
Checked 2026-12-05 (bean `ns4-nide`). Question: do the JIT, AOT and uop engines give a `Core::sharc_plus` core the same state as the interpreter? Until now `run_jit`, `run_jit_profiled`, `run_aot` and `run_uop` ran the interpreter on such a core, but the pass loop (`lean_pass_uop`, used by `lle_sharc_bench`, the pass scheduler and the LLE engine tiers) armed uop blocks on it anyway, and since [PR 806](https://github.com/ymatrix1/nord-stage-4-emulator/pull/806) FX, PNO and ORG cores are SHARC+ in the LLE.

Method: the guard is gone (`cycle_costs` keeps its own), and `census_plus_engines.rs` replays the three SHARC+ case files (`plus_cases`, `plus_census_cases`, `plus_probe_cases`: 1,134 cases) on every engine and compares the dumped state with the interpreter's word for word. First run with the guard off: **147 of 1,134 cases differ on the uop engine** (the JIT already agreed: it lowers none of these instructions).

| Rule | uop engine before | Fix | Where |
|---|---|---|---|
| NaN products (group 2) | the fast kernel gave `7FFFFFFF` where SHARC+ gives `FFFFFFFF` (47 cases) | `float_mul::plus_fix` after the fast multiply when both operands have an all-ones exponent; one test of the operands, the exact `mul_plus` only for NaN or infinity pairs | uop `Elem::mul`, `mul2`; AOT `aot_fmul`, `Pe::k_mul`, `aot_pair_exec` |
| Shift immediate, 12-bit count and bit 22 (group 6) | handler shifted by the 8-bit count (88 + 7 cases) | the lowering keeps such a word as an interpreter step, on any core (`shifter::shift_imm_plus_differs`; 0 of the 174 firmware immediates are affected) | uop `shift_imm`, AOT `lower_insn` and `aot_mem::decode` |
| `Id = MODIFY(Is, ..)` into I7 or I15 (group 3) | the flag went to the source | the handlers call `Core::modify_to` and the uop carries the wrap latch when the source or the destination is I7 or I15 | uop `modify`, `modify_imm`, `lower/moves/form.rs`; AOT `aot_xfer_reg` |
| Dual-memory flags (group 1), ASTAT/STKY loads (group 7), PC stack overflow and `SOVFI` | already equal: the engines call the interpreter's routines (`exec_dual_move_op`, `take_branch`, `push_return`) | none | pinned by the new tests |

After the fixes all 1,134 cases are equal on the uop engine, the native uop tier and the JIT, the AOT shift lowering equals the interpreter on every natively lowered shift word of the files, and 33 nested `CALL`s followed by 40 `RTS` leave the same state on the interpreter, JIT, uop and AOT paths (30 return addresses, `SOVFI` as `IRPTL` bit 7). Each fix was checked by mutation: with the fix switched off, the named test fails.

Real firmware: `lle_golden --dir DIR --check --sharc-tier uop-checked` (new: every pass of every DSP core replayed on the interpreter, a panic on the first difference) ran `idle`, `pno-key`, `org-key` and `fx-chain` at 400 ticks on the six SHARC+ cores (PNO 1 and 2, ORG 1 and 2, FX 1 and 2, started by the recorded ARM boot log, so PNO core 1 and FX core 1 do run): no difference, and the digests equal the interpreter's pins (`--sharc-tier uop` and `uop-native` too). **That run does not discriminate**: with the three fixes switched off again it passes the same way (the golden scenarios are silent, and the 88 shapes are rare in them), so it shows that the engines do not break the pins, not that the rules are exercised. The proof of the rules is the case files above.

Speed (`lle_sharc_bench`, PNO core 2 and ORG core 2 images, 300 passes, 16 warm-up, three alternating rounds, busy machine: read ratios): interpreter p50 313 to 358 us as SHARC+ and as 21489 (the cost of the rules is inside the noise); uop with `--uop-ranges probe` p50 101 to 110 us on both, about **3x faster than the interpreter**. The bench boots SHARC+ cores for the `pno`, `org` and `fx` presets now (`NS4_BENCH_21489` set boots them as 21489). Not measured: PNO core 1 and FX core 1 in the bench (their start messages come from `tools/lle_core_scripts.py`, not present on this machine).

Found on the way, not changed here: in the LLE tiers (`lle_golden --sharc-tier uop`) the uop tier is **20 to 60 times slower** than the interpreter (`pno2` 18 ms per pass against 0.5 to 0.9 ms) because `node.rs` arms the cores with the default `extent` ranges (the whole non-zero window, data tables included, so stores into them count as self-modifying code); the bench with `--uop-ranges probe` is the fast row above. Same before this change.

## Reproduce
```bash
python tools/ns4_dsp_images.py <fw_unpacked>/bank0_CODE.bin --out IMG
cd docs/research/sharc-seq
python gen_census_probe.py OUT --plus
cc21k -proc ADSP-21571 -si-revision any -g -O0 -o OUT/cens21.dxe OUT/cens.asm OUT/cens.c
python dxe2fixture.py OUT/cens21.dxe FIX.txt --code 1c0abe 1c0d90 --data 9047b 9047c --entry 1c0abe --exit 1c0d8c \
  --out 904e7 107 --sym _slot 1c0c20 --sym _st 9047c --sym _res 904e7 --sym _scr 90552 --sym _done 9047b
python census_diff.py IMG OUT/cens21.dxe FIX.txt --work WORK --target 21571 --jobs 14      # add --resume after an interruption
```
Run of 2026-11-29: Windows 11, 32 logical CPUs, 32 GB RAM, 14 shards; scratch under `C:\tmp\census21571` (git-ignored by location; `report.txt` there has all 88 shapes).

## Rerun 2026-12-21 (after the fixes): 0 non-artefact differences in 49,710 cases

Checked: 2026-12-21. Same procedure as the Reproduce section above (CCES 2.12.1, cc21k 8.16.1.0, ADSP-21571 simulator itself, 14 shards, `--jobs 14`; scratch `C:\tmp\census21571_rerun`; the model side needs `RUSTUP_TOOLCHAIN=1.100.0`; model = nord-sharc at origin/main `e13d3fef9`, recorded afterwards). Case list: 8,285 instructions, 49,710 cases; the earlier 8,287 / 49,722 included 2 instructions (12 cases of group 5, `dm(0x183, i7)` and `dm(0x204, i7)`) that `census_diff.py` now drops when it builds the list (`out_of_table`). Result: **0 non-artefact differences, 0 shapes**. The raw comparison still has 13 differing lines, all group 4 (MR in SIMD), masked by `mr_twin_artefact`, so "0 differ" counts those 13 as masked, not equal. Simulator time 1,501 s (about 25 min) against about 18 min on 2026-11-29 (not investigated). Not compared: 6 random states per instruction (seed 1), circular buffers, hardware loops, control flow, MODE writes and sites the firmware never reaches. The committed `census21_report.txt` (320 cases, 88 shapes) was the run before the SHARC+ fixes and is replaced by this one, with the run details. The 2 open MR2F cases belong to the 21489 census ([sharc-census-diff](sharc-census-diff.md)); the 21571 run has no MR2F difference.
