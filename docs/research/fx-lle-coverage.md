# FX: which effects and types have an LLE-against-native comparison

- **Checked:** 2026-12-21
- **Sources:** `tools/fx_vs_oracle.py` and [data/fx-vs-oracle.csv](data/fx-vs-oracle.csv) ([fx-vs-oracle](fx-vs-oracle.md)), the `tests_*_golden.rs` files of `crates/nord-core/src/fx/`, `FirmwareFx::DEFAULT`, [fx-enable-gating](fx-enable-gating.md). FX image of OS v1.66 (local, never committed).
- **Question:** per effect and type, is the native code compared with the firmware code running in the oracle, and what is missing?

**LLE** = firmware routine in the SHARC oracle. **Live** = the same words and stimulus through the oracle chain and the native port (null depth). **Golden** = unit test against recorded oracle output, no live run. "Default" = what the engine runs without flags: the port, or the pre-port engine path.

## 1. Coverage

| Effect, type ids | Default | Live | Golden | Missing |
|---|---|---|---|---|
| Mod 1 A-PAN, TREM (0 to 3) | port | yes, -548 .. -100 dB | yes | none (synth copy) |
| Mod 1 RM, A-WAH, WAH, PUMP (4 to 11) | port | yes with 4-frame calls; -16.4 .. -48.8 dB in the mismatching cases at the default 2 (D186) | yes | per-unit call count |
| Mod 2 PHAS, FLANG, CHOR, VIBE, ENS, SPIN (0 to 11) | port | yes, -156 .. -72 dB | yes | none (synth copy) |
| Reverb Spring (0) | port (D410) | yes, -137 .. -124 dB | yes | none (synth copy) |
| Reverb Spring variation (1) | port (D410) | **new**, -130 .. -122 dB | yes | none (synth copy) |
| Reverb Booth, Room, Stage Chorale, Hall, Cathedral (2 to 5, 7 to 11) | port (D410) | yes, -160 .. -88 dB | yes | none (synth copy) |
| Reverb Stage (6) | port (D410) | **new**, -159 .. -89 dB | yes | none (synth copy) |
| Compressor, ASSUMED gain-law words | no | yes, -553 .. -117 dB | yes | none |
| Compressor, firmware row words (D187) | port | **new**, -543 .. -110 dB | chain tool only | none |
| Compressor, `kCmpResponse` 1 words (D362) | no (opt-in) | no | no oracle output (words checked against the ARM capture, [fx-m5-m6-table](fx-m5-m6-table.md) s2) | live run |
| Amp types 1 to 6, drive and cabinet | port | no (install fails, tables in the PNO image) | yes | live run on the PNO lane |
| Amp To Rotary, LP24, HP24 (7 to 9) | port | no | LP24 / HP24 yes | live run |
| Amp EQ (bass, mid, treble) | port | no (2-frame port, 4-frame pass) | tone stack yes | 4-frame live run |
| Delay (audio path) | engine delay with firmware laws and time | no | `FwDelay` `0x1206B0` yes | port not wired; synth unit runs `0x1208AF` |
| Delay feedback effects (`kDlyFbFxType` 2 to 11) | engine | no | no | no port of the delay-fed path |
| Rotary / Leslie | engine | no | `FwLeslieE40` yes | live run (needs the PNO lane) |
| Organ unit copies (PNO image, any effect) | as above | no | no | all live runs use the FX core 1 copy |
| Piano unit multi-tap reverb `0x1211C1` | engine | no | no | port and compare |

The live runs cover FX Core 1 routines of the synth row. A match there does not cover the organ and piano variants that [fx-enable-gating](fx-enable-gating.md) s3 lists.

## 2. New measurements

`tools/fx_vs_oracle.py --only RVBM-6 REVERB1 COMPROW`: 17 cases, all `match`, level delta 0.00 dB.

| Family | What | Cases | Null depth (dB) |
|---|---|---|---|
| `RVBM-6` | Stage reverb, derived words (equal to the ARM's, [fx-enable-gating](fx-enable-gating.md) s3), amount 31 / 127 | 5 | -159.3 .. -89.3 |
| `REVERB1` | Spring variation, `FwReverb::new(1)` | 4 | -129.9 .. -122.1 |
| `COMPROW` | compressor with the firmware row words (the engine default), amount 32 / 64 / 127 | 8 | -543.3 .. -110.3 |

VERIFIED (rows of [data/fx-vs-oracle.csv](data/fx-vs-oracle.csv)). The words come from the port tables, so a null proves the routine port, not the words.

## Reproduce

```bash
uv run python -I tools/ns4_dsp_images.py target/fw_unpacked/bank0_CODE.bin --out target/DSP
```

```bash
uv run python -I tools/ns4_dsp_ldr.py target/DSP/dsp_image_0_FX.bin --sram target/FX
```

```bash
cargo build --release -p nord-sharc -p nord-tools
```

```bash
uv run python -I tools/fx_vs_oracle.py --image target/FX/core1_sram.bin --only RVBM-6 REVERB1 COMPROW --out new.csv
```

## Implications

- Every wired port that the harness can install matches, with RM, A-WAH, WAH and PUMP on 4-frame calls (at the default 2 frames their mismatching cases null only to -16.4 .. -48.8 dB, section 1). The gaps are effects the harness cannot install (amp, EQ, delay, Leslie) and the per-unit routine copies.

## Follow-ups

- Install the organ (PNO image) copies and the piano reverb wrapper in the oracle.
- 4-frame EQ option; delay port wiring.
