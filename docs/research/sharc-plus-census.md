# Census diff on the ADSP-21571 (SHARC+) simulator: model against simulator

Checked: 2026-11-29. Sources: CCES 2.12.1 ADSP-21571 cycle-accurate simulator (`sim_batch.py --target 21571`, headless), probe `gen_census_probe.py --plus`, the five DSP images of firmware v1.66 (`tools/ns4_dsp_images.py`), model `sharc_census_run` (`Core::sharc_plus`).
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

The mask differences that dominated the smoke run (STKYx, STKYy, ASTATy) are all gone once the SHARC+ masks of [sharc-plus](sharc-plus.md) are applied: **no remaining case differs in ASTATy/STKYx/STKYy for a mask reason** (groups 1, 3, 7 touch those registers through new behaviour, not through the write masks).

## Which differences can reach firmware
`census_freq.py` (65,343 occurrences, 8,970 distinct, 6 core sections; sites in [sharc-census-diff](sharc-census-diff.md)) was **not** rerun against these 88 shapes in this session. Counts per group in the firmware, and whether any site runs in a real pass (`NS4_SITE_HITS`), are open (Follow-ups). Group 1 has 219 of the 320 cases and 38 shapes, so it is the one to size first.

## Implications
* The 21489 verification does not carry over to SHARC+ for group 1 and group 6: on FX, PNO and ORG the dual-memory multiplier-plus-ALU form updates MN MV MU MI and STKY bits 7..9, and `LSHIFT`/`ASHIFT`/`ROT` immediates with bit 8..11 set take a 12-bit count. The model has the 21489 behaviour for both.
* The PNO bank routine `0x122620` and the 40-case routine runs of [sharc-routine-diff](sharc-routine-diff.md) stayed bit-exact because they do not use these forms with flags that later code reads.
* Groups 2, 3 and 4 are single-bit or NaN-payload differences; nothing here shows a wrong audio sample. No audio output is claimed to change, and none was measured.
* **No model code was changed in this session** (brief). Each group needs a probe with `census_probe.py --target 21571` before a fix, because the differing cases are random states: the exact trigger (for example NaN payload rule, or which of MR twin states) is not isolated.

## Follow-ups
1. Run `census_freq.py` over the 88 shapes (counts and sites), and `NS4_SITE_HITS` over the ones that occur in the images.
2. `census_probe.py --target 21571` on groups 1, 2, 3, 4, 6, 7 to isolate the rule (group 1 first: which of MN MV MU MI STKY 7..9 update, and with which operand), then gate each behind `sharc_plus` with `VERIFIED` tags and fixtures (`plus_cases.txt` / `plus_measured.txt`).
3. Group 5: either map the probe's memory in the model or drop `dm(imm, i7)` reads of unmapped addresses from the census (harness issue, not a core issue).
4. Add the 320 cases to the SHARC+ regression (`census_regress.rs`) once the rules are fixed.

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
