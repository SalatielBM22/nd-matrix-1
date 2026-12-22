# Synth knob to strip word maps and stage selection

- **Checked:** 2026-12-22
- **Sources (local, never committed):** OS v1.66 `bank0_CODE.bin` / `bank0_SRAM.bin` in the ARM harness (program recall from the EEPROM Store record), ORG core 2 image on `sharc-org`, factory bank `Nord Stage 4 Factory Restore RevK v1.66.ns4b`. Tools: `tools/synth_knob_words.py`, `crates/nord-tools/src/bin/synth_knob_dump.rs`. Committed data is derived numbers only: [recall](data/synth-knob-words-recall.csv) (96 programs, 225 layers), [oracle](data/synth-knob-words-oracle.csv) (128 knobs).
- **Question:** How do the synth knobs map to the firmware strip words, and how do `kFltType` and `osc_wave` select DSP stages?

## Short answer

- **Cutoff was the open map.** The ARM hands the stored knob to its cutoff sender and writes common word 1. It does not derive a word from the displayed Hz. The default host path (inverse of the idle ramp and back) saturates at 10.9 kHz; the firmware reaches 30.5 kHz (`R = 1.99`) at knob 127.
- **Stage selection is closed.** `kFltType` indexes an identity stage table and the oscillator stage follows mode and wave, on every recalled layer.
- Opt-in `--synth-knob-words` (`SynthLayer::knob_words`) applies the cutoff map. Defaults are unchanged.

## Knobs

| Knob | Law | Tag | Evidence | Max error |
|---|---|---|---|---|
| Cutoff, stored value | value cell of the sender `0xC01C56CC` = stored knob | VERIFIED run | recall CSV, 225 of 225 layers, 75 distinct knobs over 0..127 | exact |
| Cutoff, word | common word 1 = `(knob - 52) << 24` for 0..117, `CUTOFF_TOP` for 118..127 | VERIFIED run | [synth-knob-laws](synth-knob-laws.md) s3, oracle CSV column `common_word1` | exact |
| Cutoff, DSP side | index = `word / 2^24 + 52`, `fc = 13.75 Hz * 2^(index / 12)`, `R = min(tan(pi fc / 2F), 1.99)`, `2F` = 86,804.69 Hz | VERIFIED oracle | oracle CSV, 128 knobs | 2.8 cent after a constant 25.23 cent offset |
| Cutoff, between table entries (morph, edits) | geometric interpolation of the display table | ASSUMED | none | not measured |
| Resonance | settled position `128 knob / 127` | VERIFIED oracle (default, D223) | [synth-filter-links](synth-filter-links.md) | 0 (table identity) |
| Osc control | word = `-0.5 + knob / 127` | VERIFIED run | [synth-knob-laws](synth-knob-laws.md) s3 | 3e-8 of range |
| Filter env amount | word = `knob / 127` | VERIFIED run | same, D311 | 128 of 128 rows |
| Amp, filter, osc ADR | rate index = `knob - 64` | VERIFIED run (default) | same | exact |
| Key tracking | `{0, 1/3, 2/3, 1}` | VERIFIED run | same | exact |

The oracle's 25.23 cent offset is a constant of the synthetic voice of that harness (the D276 probe shows the same; the note and the voice word do not change it). Its origin is not found. The absolute unit rests on the D276 real program rows, not on this run.

### Cutoff: display against firmware

| Range | Display Hz against the firmware corner |
|---|---|
| knobs 0..117 | display rounding only, at most 4.7 % (79 cent, knob 75: display 1000 Hz, firmware 1046.5 Hz) |
| knobs 118..127 | steeper `CUTOFF_TOP` words, up to 30.5 kHz |
| default host path | clips at 10.9 kHz (`strip_map.rs`), so every corner above that is lost |

## Types and waves

| Selector | Stage (strip word) | Layers | Mismatches |
|---|---|---|---|
| `kFltType` 0, LP12 | word 1 = `0x1253BD` | 68 | 0 |
| `kFltType` 1, LP24 | `0x12566E` | 44 | 0 |
| `kFltType` 2, Ladder24 | `0x12549D` | 36 | 0 |
| `kFltType` 3 | `0x1257B2` (opt-in `--synth-stage3`) | 27 | 0 |
| `kFltType` 4, BP | `0x125913` | 18 | 0 |
| `kFltType` 5, HP | `0x125A50` | 11 | 0 |
| filter off | `0x125B79` | 21 | 0 |
| Analog, category and wave | word 0 = [synth-wave-types.csv](data/synth-wave-types.csv) | 134 | 0 |
| SAMPLES | word 0 = `0x124B6D` | 52 | 0 |
| FM | word 0 = `0x124269` or `0x12453F` | 33 | 0 |
| Wavetable | word 0 = `0x1247B6` | 6 | 0 |

The ARM tables (`bank0_CODE` offsets `0x2F72F0`, 7 filter entries, and `0x2FA050`, 74 wave entries) match the committed data (`synth_knob_words.py tables`). The host selection is tested against the recall in `crates/nord-core/src/synth/tests_knob_select.rs`.

## What the opt-in does

`SynthLayer::knob_words` with the strip chain:

1. multiplies the static cutoff by `firmware corner / displayed Hz` of the stored knob (`synth/fw_knob_words.rs`);
2. replaces the `strip_word_for_cutoff` round trip by a clip at `R = 1.99`;
3. gives the Ladder24 stage a position that is not clipped above knob 117.

The fitted type and row cutoff factors stay (EMPIRICAL, not in the firmware). Add `--synth-filter-law 1.0` to drop them.

## Reproduce

```bash
cargo run --release -p nord-tools --bin synth_knob_dump -- PROGRAM_DIR > knobs.tsv
```

```bash
uv run --with unicorn --with capstone --with numpy python tools/synth_knob_words.py recall target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --eeprom target/oled/eeprom.bin --knobs knobs.tsv --jobs 4 --programs PROGRAM_DIR NAME... --csv docs/research/data/synth-knob-words-recall.csv
```

```bash
NS4_ORG_IMAGE=DIR/core2_sram.bin python tools/synth_knob_words.py oracle --csv docs/research/data/synth-knob-words-oracle.csv
```

```bash
python tools/synth_knob_words.py tables target/fw_unpacked/bank0_CODE.bin
```

## Flip numbers

Factory bank, 384 programs, `program_sweep` with and without `--synth-knob-words`, default render settings (96,000 frames per program). Measured 2026-12-22.

| Measure | `default` mode: off / on | `firmware` mode: off / on |
|---|---|---|
| Panics, silent programs, NaN, Inf | 0 / 0 | 0 / 0 |
| Clipped samples, all programs | 206 / 203 | 5320 / 5317 |
| Programs whose statistics differ at all | 214 of 384 | not counted |
| Level change above 0.01 dB / 0.5 dB / 1 dB / 3 dB | 50 / 2 / 2 / 0 | 50 / 2 / 2 / 0 |
| Level change range (mean) | -2.61 to +2.15 dB (-0.002) | same |

The largest changes are `Danceflr Peak MW` (quieter) and `ScissorSplit Whl` (louder). An RMS sweep does not measure brightness, so it bounds level and safety only.

```bash
cargo run --release -p nord-tools --bin program_sweep -- BACKUP.ns4b --skip 0 --limit 4 --synth-knob-words
```

The sweep keeps every loaded sound in memory; run it in small `--skip` / `--limit` chunks on a 16 GB machine.

`synth_validate.py` mean: **not measured**. It needs the Part A lesson video, whose download was refused in the measuring container. `render_hash` output without the flag is byte-identical to `origin/main`.

```bash
python tools/synth_validate.py run --video PART_A.webm --backup BACKUP.ns4b --workdir SCRATCH_DIR
```

Run it once as written (flag off) and once with `--extra=--synth-knob-words` and another `--workdir` (flag on, Part A clips only).

## Implications

- The knob maps and stage selection of the synth strip are no longer the largest assumption. What remains is listed below.
- A default flip changes the brightness of every program with a corner above 10.9 kHz, so it needs the hardware clip score and the owner's call.

## Follow-ups

1. Run `synth_validate.py` with and without `--synth-knob-words` (needs the Part A lesson video, not available in the measuring container).
2. Shape word link `DM(0xE02EE)` to `DM(0xC271A)` is still ASSUMED (the probe read 0; not run end to end).
3. Analog waves without a firmware stage model: category 0 (PURE, classic oscillators), (1,1), (1,2), (2,0), (3,0) (separate `fw_shape`), (3,1), (4,6).
4. Cutoff between knobs (morph) is interpolated, not traced.
