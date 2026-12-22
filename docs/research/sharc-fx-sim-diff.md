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

Each case copies the routine (and what it calls) into the simulator and the model, seeds random registers in the FX pass context (`MODE1 = 0x1E10000`) and the words the routine touches, calls it from the probe slot, and compares the 107 state words, the scratch table and every watched DM word. The model runs as a SHARC+ core. `STKY`/`STKYy` bit 22 (`PCEM`) is masked: the probe sets it. Copies: FX core 2, FX core 1, PNO core 1. ORG holds no copy of these routines.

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
| spin | 3 | 24 | exact (PNO case 2 did not return while `CBUFEN` was off) |
| Leslie `0x1256AD` | PNO (only copy) | 6 (calls 0, 1, 7, 40, 200, 600) | exact |
| multi-tap reverb `0x120FDB` | FX 2, FX 1 | 12 | exact, with edited tap words (see below) |
| multi-tap reverb `0x120DFF` | PNO | 12 | exact, with edited tap words (its tap lists are at PM `0x95000`; the earlier difference was the scenario not setting them) |
| spring reverb `0x12435C` and its core `0x123F61` | FX 2 | 24 (types 0 and 1, 16 / 24 word delay lines) | exact |
| piano multi-tap reverb `0x1211C1` (`0x120FE5` in PNO) | 3 | 12 | exact, with edited tap words |

The same cases on a 21489-rules core (the rules of the `sharc-fx` oracle) differ from the simulator only in flag registers for every exact routine (`adsp21489_beyond_flags` 0 in the report).

## Model gap found and fixed

In SIMD mode the simulator applies system-register operations to the complement register as well (`USTAT1`/`2`, `USTAT3`/`4`, `ASTATx`/`y`, `STKYx`/`y`):

| Operation | Measured behaviour |
|---|---|
| `BIT SET/CLR/TGL` | both registers |
| `BIT TST/XOR` | PEy's `BTF` (`ASTATy` bit 18) holds the test of the complement register; of the register itself if it has none (`MODE1`) |
| immediate load of `USTAT` | both registers, in both directions |

328 bit-operation cases, 0 differences after the fix ([D1095](../decisions/D1095-simd-bit-operations-and-ustat-loads-also-act-on-the-complement.md)). Tests: `simd_bit_tests_give_pey_the_complement_registers_result`, `simd_bit_writes_apply_to_the_complement_register_too`, `simd_immediate_loads_of_the_user_status_registers_fill_both`.

### Moves, loads and stores (D1138)

The same complement rule holds for every other access: the PEy side of a paired register is its complement, whichever of the two the instruction names.

| Form (SIMD) | PEx | PEy |
|---|---|---|
| `pair = Dreg`, `pair = DM(a)`, `pair = imm` | named register | complement (from `Sn`, `a + 1`, the same value) |
| `Dreg = pair`, `DM(a) = pair` | named register | complement (to `Sn`, `a + 1`) |
| `pair = pair` | named = source | complement = source's complement (`ASTATx = ASTATy` swaps) |
| `pair = I0` | named | the same value |
| `STKYx/y = STKYy/x`, SHARC+ only | named = source | the named register's new value (sequential) |

```bash
uv run python -I docs/research/sharc-seq/simd_sysreg_probe.py OUT/fx21.dxe docs/research/sharc-seq/fx21_fixture.txt \
  --work WORK --easm CCES/easm21k.exe --elfdump CCES/elfdump.exe --census-run target/release/sharc_census_run
```

(21489: the census probe, `census_fixture.txt`, `--target 21489`.) 294 cases, 0 differences on both simulators.

All effect routines were run again after D1138: every row of the table above is exact.

## Circular buffers and the multi-tap reverb (D1110)

The firmware sets `MODE1.CBUFEN` at start-up; the first runs of this note did not. The harness now does (`MODE1 = 0x1E10000`), and every routine was run again: no exact result changed.

The multi-tap reverb had not returned on the simulator: it stalled at the delay-line load `R1 = DM(I2, M4)` (`0x120E8C`, found by patching `RTS` into `0x120D8A`) with `I2 = 0xC00B555C` on the model. Two causes:

1. **Model gap.** SHARC+ compares a stepped index with `B` and `B + L` as signed words; the model compared them unsigned and did not wrap a negative step that ends below zero.
2. **Scenario.** The tap lists (PM `0x9437A..0x943AF`) carry `+-0x40000000` in some modify words, which cancels over a pair; the read between the pair is outside the simulator's memory even with the fix. `tap_without_flag` (`fx_sim_cases.py`) removes that multiple when what is left is a short step, so the reverb rows compare the routine with **edited tap words**, not the firmware's.

`dag_probe.py` steps `I2` by post-modify and by `MODIFY` in 400 cases (random large bases, lengths and steps) and counts the cases each rule gets right:

| Rule for the bounds test | ADSP-21571 |
|---|---|
| `nord-sharc` after D1110; signed compare | 400 of 400 |
| sign of the 32-bit difference | 328 |
| exact arithmetic without overflow | 280 |
| unsigned compare (the model before) | 232 |

The ADSP-21489 simulator follows a different rule, now in the model for 214xx cores ([D1160](../decisions/D1160-214xx-circular-buffer-bounds-are-not-cut-to-32-bits.md)). The bounds are not cut to 32 bits:

| Step | Wraps when | Result |
|---|---|---|
| `M >= 0` | `I + M` (32-bit word) `>= B + L`, with `B + L` allowed above `0xFFFFFFFF` | `I + M - L` |
| `M < 0` | the true sum `I + M` (may be negative) `< B` | sum `+ L`; `0xFFFFFFFF` if that is still negative |

| Cases (`dag_probe.py --target 21489`) | Model after | Model before (unsigned 32-bit) |
|---|---|---|
| 400 random, seed 5 | 400 | 338 |
| 400 random, `--seed 77` | 400 | 346 |
| 600 on and next to every bound, `--edges` | 595 | 489 |

The rule was found on the seed 5 set; the other two sets were run after it was written down. The 5 misses have `L > 0x80000000` and a positive step, where the simulator reads `0xFFFFFFFF`; not explained. On the 21489, `MODIFY` cases dominate; post-modify loads are only run where `I` is in real memory. Buffers at internal-memory addresses with `|M| <= L <= B` give the same result under the old and new rules.

**Flagged tap words.** What the hardware reads through them is not decidable here: the address they produce is outside memory the simulator maps, and such a load stalls it. The model reads zero there.

```bash
uv run python -I docs/research/sharc-seq/dag_probe.py IMG/FX/core2_sram.bin OUT/fx21.dxe \
  docs/research/sharc-seq/fx21_fixture.txt --work WORK --census-run target/release/sharc_census_run
```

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

- Flagged tap words: bean `ns4-xawx`.
