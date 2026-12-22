# Effect routines on the ADSP-21571 simulator against the model

Checked: 2026-12-22. Sources: FX, PNO and ORG DSP images (`tools/ns4_dsp_ldr.py --sram`), CCES 2.12.1 ADSP-21571 cycle-accurate simulator (`TpsdkServer`), `docs/research/sharc-seq/fx_sim_*.py`.
Question: do the effect routines run bit for bit the same on the simulator and on `nord-sharc`?

## Already covered before this run

| What | By |
|---|---|
| PNO oscillator bank `0x122620`, mix stage `0x12268F` | [sharc-routine-diff](sharc-routine-diff.md) (simulator) |
| Single instructions of all images | [sharc-census-diff](sharc-census-diff.md), [sharc-plus-census](sharc-plus-census.md) (simulator) |
| Effect routines | only model against the native ports ([fx-lle-coverage](fx-lle-coverage.md)); no simulator run |

## Method

Each case copies the routine (and what it calls) into the simulator and the model, seeds random registers in the FX pass context (`MODE1 = 0xE10000`) and the words the routine touches, calls it from the probe slot, and compares the 107 state words, the scratch table and every watched DM word. The model runs as a SHARC+ core. `STKY`/`STKYy` bit 22 (`PCEM`) is masked: the probe sets it. Copies: FX core 2, FX core 1, PNO core 1. ORG holds no copy of these routines.

## Result

"Exact" means every state word and watched word is equal. A run verifies a delta, not a cause.

| Routine | Copies | Cases per copy | Result |
|---|---|---|---|
| delay | 3 | 24 | exact |
| delay, synth variant | 3 | 24 | exact |
| delay, ring variant | 3 | 24 | exact |
| compressor | 3 | 24 | exact |
| amp drive | 3 | 24 | exact |
| cabinet, second cabinet entry | 3 | 24 | exact after the model fix below (9 of 24 differed in `ASTATy` bit 18) |
| tone stack, two forms; 24 dB low-pass | 3 | 24 | exact |
| tremolo, auto-pan, pump | 3 | 24 | exact |
| chorus 4 and 5, flanger, phaser 0 and 1, vibe | 3 | 24 | exact |
| ensemble | 3 | 24 | exact |
| ring modulator, wah, auto-wah | 3 | 24 | exact |
| spin | FX 2, FX 1 | 24 | exact |
| spin | PNO | 24 | 23 exact; case 2 does not return on the simulator (also alone). The model completes, and the same scenario is exact on both FX copies. Cause unknown |
| Leslie `0x1256AD` | PNO (only copy) | 6 (calls 0, 1, 7, 40, 200, 600) | exact |
| multi-tap reverb wrapper `0x120FDB` / `0x120DFF` | 3 | 0 | not runnable: case 0 does not return on the simulator (see below) |
| spring reverb `0x12435C` and its core `0x123F61` | FX 2 | 24 (types 0 and 1, 16 / 24 word delay lines) | exact |
| piano multi-tap reverb `0x1211C1` | FX 2 | 0 | not run: it calls the same core `0x120D8A` as `0x120FDB` |

The same cases on a 21489-rules core (the rules of the `sharc-fx` oracle) differ from the simulator only in flag registers for every exact routine (`adsp21489_beyond_flags` 0 in the report).

## Model gap found and fixed

In SIMD mode the simulator applies system-register operations to the complement register as well (`USTAT1`/`2`, `USTAT3`/`4`, `ASTATx`/`y`, `STKYx`/`y`):

| Operation | Measured behaviour |
|---|---|
| `BIT SET/CLR/TGL` | both registers |
| `BIT TST/XOR` | PEy's `BTF` (`ASTATy` bit 18) holds the test of the complement register; of the register itself if it has none (`MODE1`) |
| immediate load of `USTAT` | both registers, in both directions |

328 bit-operation cases, 0 differences after the fix ([D1095](../decisions/D1095-simd-bit-operations-and-ustat-loads-also-act-on-the-complement.md)). Tests: `simd_bit_tests_give_pey_the_complement_registers_result`, `simd_bit_writes_apply_to_the_complement_register_too`, `simd_immediate_loads_of_the_user_status_registers_fill_both`. Not measured: `STKYy` to `STKYx`, immediate loads of `ASTATy`/`STKYy`, `USTAT` register moves and memory loads in SIMD.

## Where the multi-tap reverb stops (FX core 2, case 0)

`RTS` patched into the core `0x120D8A`: every cut up to `0x120E8C` returns, the cut at `0x120E90` does not, so the stall is at the delay line load `R1 = DM(I2, M4)` (`0x120E8C`). On the model `I2 = 0xC00B555C` there, outside any memory: the earlier `R0 = DM(I2, M4)` (`0x120DE8`) post-modified `I2 = 0xB4800` (the moved delay line) by `M4 = 0xC0000C56`, a tap word read with `M4 = PM(I10, M9)`. The model completes the call. Not established: whether the tap word is what the hardware reads at that point or an error of the scenario (moved addresses, unset table), and how the hardware DAG treats it.

## Limits of this simulator as a reference

| Limit | What the harness does |
|---|---|
| Writes at and above `0xB8000`, `0xC4000`, `0xE4000` (L1 blocks 1, 2, 3) read back as zero | scenario words are moved below |
| L2 is not read | the reverb's delay lines are moved to block 1 |
| The probe's code and tables occupy words the firmware uses | those scenario words and their pointers are moved |
| Words a routine reads but no case writes keep the previous case's value | they are written and watched too |
| In one long session, some routines differ after others ran from overlapping addresses (delay ring PNO, chorus 5 FX 1; exact when run per routine). Stale decoded instructions is a guess | run one routine per session (`--only`) |
| Register reads at a breakpoint are pipeline-stale | only end states are compared |

## Reproduce

```bash
uv run python -I tools/ns4_dsp_ldr.py <image> --sram IMG/FX        # core{1,2}_sram.bin; likewise IMG/PNO
uv run python -I docs/research/sharc-seq/gen_census_probe.py OUT --plus --data-section seg_l1_block1
cc21k -proc ADSP-21571 -si-revision any -g -O0 -o OUT/fx21.dxe OUT/cens.asm OUT/cens.c
cargo build --release -p nord-sharc
uv run python -I docs/research/sharc-seq/fx_sim_diff.py IMG OUT/fx21.dxe docs/research/sharc-seq/fx21_fixture.txt \
  --work WORK --boot-script target/bulk/pno_core1.script \
  --sharc-fx target/release/sharc-fx --census-run target/release/sharc_census_run --only delay
```

`--only` takes routine names (`ROUTINES` in `fx_sim_diff.py`); a session costs about 140 s of simulator start-up. `WORK/report.json` holds the counts. The fixture was cut with `dxe2fixture.py OUT/fx21.dxe docs/research/sharc-seq/fx21_fixture.txt --code 1c0abe 1c0d90 --data b6b00 b6b01 --entry 1c0abe --exit 1c0d8c --out b6b6c 107 --sym _slot 1c0c20 --sym _st b6b01 --sym _res b6b6c --sym _scr b6bd7 --sym _done b6b00`.

## Implications

- The effect routines that ran are bit-exact on the model after one gap in SIMD system-register handling; the native ports checked against the model inherit that evidence.
- A routine that depends on PEy's `BTF` or on `USTAT` pairs was wrong before D1095.

## Follow-ups

- Reverb core, PNO spin case 2, piano multi-tap reverb and spring reverb: bean `ns4-xawx`.
- Measure the unmeasured SIMD system-register forms listed above.
