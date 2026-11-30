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
`census_freq.py` (65,343 occurrences, 8,970 distinct, 6 core sections; sites in [sharc-census-diff](sharc-census-diff.md)) was **not** rerun against these 88 shapes in this session. Counts per group in the firmware, and whether any site runs in a real pass (`NS4_SITE_HITS`), are open (Follow-ups). Group 1 has 219 of the 320 cases and 38 shapes, so it is the one to size first.

## Implications
* The 21489 verification does not carry over to SHARC+ for group 1 and group 6: on FX, PNO and ORG the dual-memory multiplier-plus-ALU form updates MN MV MU MI and STKY bits 7..9, and `LSHIFT`/`ASHIFT` immediates with a positive low byte and bits 8..11 set shift by 32 or more. The model now has the SHARC+ behaviour for both; the groups were found by random states, so the firmware sites that execute them are still unsized (follow-up 1).
* The PNO bank routine `0x122620` and the 40-case routine runs of [sharc-routine-diff](sharc-routine-diff.md) stayed bit-exact because they do not use these forms with flags that later code reads.
* Groups 2, 3 and 4 are single-bit or NaN-payload differences; nothing here shows a wrong audio sample. No audio output is claimed to change, and none was measured.
* Model changes (all gated on `Core::sharc_plus`, so the 21489 rules and their fixtures are untouched): `dualmove.rs`, `float_mul.rs` (`mul_plus`), `dag.rs` + `dag_modes.rs` (CB7S/CB15S with `L = 0`, `modify_to`), `moves.rs` (system-register loads), `shifter.rs` (`shift_imm_params_for`, bit 22). `shifter.rs` was split into `shifter/mod.rs` (immediate forms) and `shifter/unit.rs` (the datapath) on 2026-11-30, behaviour identical.

## Follow-ups
0. Done 2026-11-29: items 2 to 4 below for groups 1 to 7, see the table above.
1. Run `census_freq.py` over the 88 shapes (counts and sites), and `NS4_SITE_HITS` over the ones that occur in the images (bean `ns4-ibvi`).
2. (done) probes and gated fixes. 3. (done) group 5 and 4 excluded in `census_diff.py`. 4. (done) `plus_census_*.txt` and `plus_probe_*.txt` replayed by `census_regress.rs`.
5. Port the five SHARC+ rules to the JIT, AOT and uop engines on `sharc_plus` cores (bean `ns4-nide`). A guard is in: `run_jit`, `run_jit_profiled`, `run_aot` and `run_uop` run the interpreter when `sharc_plus` is set, one test per engine; the cost is that `sharc_run` SHARC+ cores lose JIT speed until the port. `shifter.rs` split done.
6. Probe the open points of the resolution section (CB boundary `new == B` and the immediate `MODIFY` with `Id != Is`, FEXT/FDEP len 0 with position >= 56, ASTAT/STKY stores in SIMD, CB interrupt with `L = 0`) before the CCES trial ends.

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
