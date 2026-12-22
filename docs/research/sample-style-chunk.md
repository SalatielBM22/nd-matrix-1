# The `\0sty` chunk of an `.nsmp4`: the per-sample preset of a SAMPLES layer

- **Checked:** 2026-12-20
- **Sources:** Factory Restore RevK v1.66 (`.reference/`, 195 `.nsmp4`, 213 SAMPLES layers in 384 programs); `crates/nord-tools/src/bin/sample_style_probe.rs` (program side), `tools/sample_style_decode.py` (chunk side and scoring), `crates/nord-core/src/cbin/sample_style.rs`; firmware `bank0_CODE.bin` (OS v1.66, `docs/research/arm-edit-params.csv` rows 361 and 384); manual p.28-29, p.37.
- **Question:** the manual says a normal sample load sets Amp Env and Velocity "to values defined in the Sample itself" (p.28-29, p.37). Where are those values, and what do `kSmpDynamic` and the other per-sample fields look like across the bank? (PR 965 used one layer-wide `ASSUMED` constant set.)

Numbers only; no sample audio or firmware bytes are committed.

## 1. Chunk inventory

Every `.nsmp4` holds `\0hdr` (112 B), `\0cat` (8 B), `\0map` (2,024 B or more), one `\0stk` per stroke, `\0sty` and `meta` (12 B): 195 of 195 files. `\0sty` is 92 bytes in 172 files (library 4.1) and 108 bytes in 23 files (4.2: a 16-byte extension table at `+92`). The repo parsed `hdr`, `map` and `stk` only.

## 2. Method

A layer that keeps its sample preset stores the preset values, a programmer's edit breaks the match. So for every SAMPLES layer of the 384 factory programs (213 layers, `sample_style_probe`) the stored Amp knobs, amp velocity, vibrato rate and filter fields are joined with the `\0sty` bytes of the sample the layer points at, and each byte offset is scored for how often it equals (or functionally determines) each stored field. A control group of the 422 non-sample layers (`sample_style_probe --all`) separates "the program default" from "written by the sample load".

## 3. Decoded fields (EMPIRICAL)

| Preset field | `sty` byte | Law | Factory layers that store it |
|---|---|---|---|
| Amp velocity setting `0..=3` | `+3` | as is | 178 of 213 (83.6 %) |
| Vibrato rate | `+7` | `0` = the 5.5 Hz default (raw 74), else raw = byte - 1, `2 + 6 raw / 127` Hz | 202 of 213 (94.8 %) |
| Amp release knob | `+79` (three values, the first is the preset); 108-byte records with `+95 == 1` use `+98` | index into `ENV_RELEASE_MS_TABLE` | 149 of 213 (70.0 %) |
| Amp decay | none | Hold, knob 127 | 203 of 213 (95.3 %) |
| Amp attack | none | knob 0 (0.5 ms) | 186 of 213 (87.3 %) |
| Filter | none | Off (manual p.29) | 137 of 213 (64 %) store Off; the 76 others are programmer edits |

`python tools/sample_style_decode.py <backup.ns4b> layers.jsonl` reproduces the table.

- **Vibrato rate is written by the load.** The control group stores 5.5 Hz on 311 of 368 Analog layers (the default), while the SAMPLES layers store 5.02 Hz on 124, 4.03 Hz on 29 and 5.5 Hz on only 20. The byte-7 to rate map is functional: byte 44 gives 4.031 Hz on 29 of 29 layers, 65 gives 5.024 Hz on 120 of 124, 12 gives 2.520 Hz on 6 of 6. The 5.5 Hz the engine used for every sample was the menu default (manual p.37), not a preset.
- **Release is per key range.** Bytes `+79..+81` hold three values, most often decreasing (`49, 40, 34`; `72, 72, 59`). The stored layer value equals the first on 137 layers and no other index alone, so the first is the preset. What the other two select (key range, velocity or the dynamics option) is open: stored layers with `smp_dynamic != 0` do not follow index 1 or 2.
- **The 4.2 extension.** 13 sample libraries (Spitfire / Supreme strings) carry `+95 == 1` and a table `57, 39, 53, 68, 34, 49, 91, 32, 43` at `+96..`; the 13 layers that use them store release 53, which is `+98`, not `+79` (49). One family, so the byte choice is a fit.
- **Not carried by the chunk:** attack, decay, filter, LFO. Attack and decay are the same knobs on 87 % and 95 % of the layers, the rest are edits. Of the 27 layers that store a non-zero attack, 9 are `kSmpDynamic` 2 or 3 (see s4).

## 4. `kSmpDynamic` across the bank

The firmware edit table gives `Edt_Syn_kSmpDynamic` range `0..=3`, default 0 (`arm-edit-params.csv` row 361; the field is 2 bits at sound `+125`). The factory layers store 0 on 193, 1 on 11, 2 on 4 and 3 on 5. The manual lists three options (Natural, No Dyn, Fast Atk).

- All 9 layers with value 2 or 3 store a non-zero Amp attack (21 to 87), as an author does after removing the natural attack; 10 of 11 value-1 layers store attack 0. That fits value 2 = Fast Atk.
- Value 3 is therefore read as both options (bit 0 No Dyn, bit 1 Fast Atk). ASSUMED: no firmware string for the options was found (`Natural`, `No Dyn`, `Fast Atk` are not plain strings in `bank0_CODE.bin`), and the ARM routine that reads the word was not traced.
- Before this change a program load dropped the word (only the packed bits survived), so every factory layer played Natural. It now reaches the engine (`SynthLayerRaw::smp_dynamic`, `synth_params.rs`).
- `NO_DYN_VELOCITY` (100) and `FAST_ATK_SKIP_SEC` (0.040) are still unsourced. The chunk has two more triples, `+82..+84` (`0, 0, 0`; `25, 25, 19`; `31, 31, 25` ...) and `+85..+87` (`127, 127, 127`; `62, 74, 86`; `50, 50, 38`), that look like three per-range values; no stored program field matched them.

## 5. Not decoded

Bytes `+14..+16`, `+18..+20`, `+22..+24` (three values each, 0..112), the three 12-byte groups at `+45`, `+57`, `+69` (a u16 such as `1000` or `3000`, three `0 / 255` flags, two more bytes), `+82..+87`, and the 4.2 extension are not matched by any stored layer field (purity under 70 % against every field tried: envelopes, filter, LFO, key tracking, vibrato amount and delay, resonance, drive). Vibrato **amount** is `5.0` on 210 of 213 sample layers, so the per-sample amount range of manual p.37 cannot be checked against stored programs (OQ81).

## 6. Octave (item 5 of the follow-up)

The raw 4-bit two's complement octave word of all 635 enabled Synth layers (`sample_style_probe --all`, read from the stored Synth block of the `.ns4p` (`embedded_synth_slice`), not from the repacked one: the decoder and the packer clamp the octave to +-2, so a repacked read could not show a larger value; `0x32` Layer `+62`) holds only `-2..=2` (3 / 42 / 510 / 75 / 5 for -2 / -1 / 0 / 1 / 2). The firmware edit range is `-6..6` (`Edt_Syn_kOctaveShift`, `arm-edit-params.csv` row 304), the field is 4 bits (`-8..7`). The factory data cannot show the per-zone limit; the clamp lives in the ARM edit handler, not traced (OQ65).

## 7. Osc Ctrl on WAVE and PURE pulses (OQ67)

`sample_style_probe --all` also prints the stored Osc Ctrl (`0..10`) and the wave of every layer. The 15 WAVE (wavetable) layers store `0` on 9 and 1.7, 2.3, 2.5, 4.0, 4.3, 5.7 on 6. The 29 pulse layers include 2 PURE Pulse 33 / 10 layers, both with Osc Ctrl 0. The manual says OSC CTRL does not affect WAVE (p.31) or the fixed pulses (p.30); the load path still maps the stored word, which is audible only on those 6 WAVE layers.

## Implications

- `SampleStyle` (`cbin/sample_style.rs`) and `SamplePreset::resolve` give each sample its own amp velocity, release and vibrato rate; a sound without the chunk keeps the old `ASSUMED` constants. The preset is applied after the sample has decoded, for the drawer, the Program list and file loads (`library/poll.rs`); program loads and Preset Library loads keep their stored values.
- The attack (0.5 ms) and decay (Hold) are knob values seen on 87 % and 95 % of the layers, not read from the chunk.

## Follow-ups

- Trace the ARM sample loader (`0xC01D710C`, `tools/arm_sample_probe.py bind_layer`) for the reads of the `sty` payload; the tag is not a string in the image, so it is compared as an immediate.
- Decode the 12-byte groups and the two triples by writing a layer through the ARM harness with a controlled `sty`.
- Name the four `kSmpDynamic` values from the firmware (the display strings are not ASCII in the image).

## 8. `kSmpDynamic` in the ARM recall (OQ78)

Checked 2026-12-22. Factory program `1905 Orchestra` with the layer A field (`.ns4p` sound base + 125, 2 bits) set to 0..3, `tools/arm_dsp_capture.py one` (v1.66, no sample bound).

| Stored | `DM(0xC15BB)` at load (PNO 2 2, ORG 2 1, ORG 2 2) | Tag |
|---|---|---|
| 0 | `0x00000000` | VERIFIED (run) |
| 1 | `0x7FFFFFFF` | VERIFIED (run) |
| 2 | `0x7FFFFFFF` | VERIFIED (run) |
| 3 | `0x00000000` | VERIFIED (run) |

No other message differs between the four runs (15,211 each, keys 36, 60, 84). What the word does, and whether key-time behaviour changes with a sample bound, were not checked. Value 3 writing the same word as value 0 counts against the engine's `ASSUMED` "3 = No Dyn and Fast Atk" (`synth/sample_dyn.rs`) without settling it.

## ARM parser of the chunk (OQ77)

Checked 2026-12-22, OS v1.66, `Carina Accordion 1_PS 4.1.nsmp4` (92 byte `sty`), `tools/sty_parse_map.py` ([data/sty-parse-map.csv](data/sty-parse-map.csv)): the real loader, one probed byte per run. Tag: VERIFIED (run).

The loader reads the chunk; a parser from about `0xC01D2440` consumes it byte by byte and copies a `0x17C` byte struct to the sample object at `+0xFC` (copy at `0xC01D2988`).

| `sty` bytes | Object offset | Form |
|---|---|---|
| `+0` | `+0x150` | one byte in a word |
| `+1..+42` | `+0x158 + 4 (i - 1)` | one byte per word |
| `+43..+78` | `+0x200 + 4 g + 0xC f` for the BE `u32` at `43 + 12 g + 4 f`, `g`, `f` in 0..2 | three groups of three big-endian `u32` |
| `+79..+87` | `+0x224 + 4 (i - 79)` | one byte per word |
| `+88`, `+90` | `+0x248`, `+0x250` | flag (nonzero is 1) |
| `+89` | `+0x24C` | one byte |
| `+91` | not stored | |

This corrects the group start `+45 / +57 / +69` assumed above: the groups start at `+43 / +55 / +67`. The 4.2 extension at `+92..` was not probed. Which routine consumes the object fields, and so what each one does, was not traced.

## What the ARM does with the parsed fields (OQ77)

Checked 2026-12-22, OS v1.66, `tools/sty_apply_map.py` ([data/sty-apply-map.csv](data/sty-apply-map.csv)). Routine `0xC01C1ACC(layer + 0x238, object + 0xFC)` writes the parsed struct into a parameter block of the synth layer; one case of the ARM apply switch calls it (`0xC0019384`). Its first argument is the block of the synth layer object the apply switch passes (entry 0 of `0xC05B028C`). The tool calls it directly on one sample and changes one field at a time (bytes 1, 64, 100, 127; the `u32` fields 10, 1000, 2000). Tag: VERIFIED (run) for destination and law at those probes.

| `sty` bytes | Block offset | Written value |
|---|---|---|
| `u32` at `43 + 12 g` (`g` 0..2) | `0x180 + 8 g` | float `n` |
| `u32` at `47 + 12 g` | `0x1B0 + 8 g` | float `n / 10` |
| `u32` at `51 + 12 g` | `0x198 + 8 g` | float `n / 10` |
| 79, 80, 81 | `0x1F4`, `0x1FC`, `0x204` | `(n - 64) << 24` |
| 82, 83, 84, only when byte 88 is nonzero | `0x1DC`, `0x1E4`, `0x1EC` | `(n - 64) << 24` |
| 85, 86, 87 | `0x20C`, `0x214`, `0x21C` | `(n - 64) << 24` |
| 14, 15, 16 | `0xBC`, `0xC4`, `0xCC` | float `n / 127` |
| 18, 19, 20 | `0xA4`, `0xAC`, `0xB4` | float `n / 127` |
| 28, 29, 30 | `0x118`, `0x128`, `0x130` | float `n / 127` |
| 33, 34, 38 | `0x15C`, `0x164`, `0x16C` | float `n / 127` |
| 8; 9; 12 | `0x1C`; `0x2C`, `0x30`; `0x48` | `n` |
| 22, 23, 24, 32, 89 | `0xD4`, `0xDC`, `0xE4`, `0x154`, `0x1C8` | `n` |
| 26, 27 | `0x100`, `0x108` | `n + 1` |
| 6 | `0x9`, `0x24` | flags `n == 127`, `n != 127` |

The 82..84 rows are not in the CSV: they need byte 88 set (`sty_apply_map.py ... --set-field 0x14c=1`).

Correction (2026-12-22): the first version of this tool passed another object (`0x90682C80`) and saw the routine end in a fault. With the object above it returns, the laws are unchanged and two destinations (`0x20`, `0x34`; eight CSV rows) drop out.

Not covered: other bytes are read and change nothing at these probes on this sample (they may be gated, as 82..84 are).

## Which DSP words the block reaches (OQ77)

Checked 2026-12-22, OS v1.66, `tools/sty_send_map.py` ([data/sty-send-map.csv](data/sty-send-map.csv)). The block is split into eight groups; each group object holds a reader function at `+4`, and each reader takes the block address and sends host-to-DSP words. The tool calls the readers directly (the harness key press does not run them, and what schedules them was not traced), changes one parsed field to two values and lists the DM words that differ. Same sample, gates as the sample has them. Every word goes to ORG core 1, ORG core 2 and PNO core 2 with the same value (CSV columns `chip`, `core`). Tag: VERIFIED (run) for "this field changes these words"; only the PNO core 2 reader of `0xB16C2` is traced (below), so no sound parameter is named. Eight idle passes of ORG core 2 (`sharc-org --rwatch`) load none of the per-key tables, so a reader needs a playing voice.

| Reader | DM words | `sty` bytes that change them | Shape |
|---|---|---|---|
| `0xC01BE108` | `0xB1CCE..0xB1D4D` | 47, 59, 71 (one half of the word), 51, 63, 75 (other half) | runs of up to 64 words per key range; `0x3800` halves move |
| `0xC01BE108` | `0xB1D4F..0xB1FD2` | 43, 55, 67, 89 | float words, up to 640 |
| `0xC01BBE4C` | `0xB16C2..0xB1742` (129 words) | 79, 80, 81, 85, 86, 87 | low 3 bytes from 79..81, high byte from 85..87 |
| `0xC01BF400` | `0xB13BC..0xB143C` (129 words) | 26, 27 | index words |
| `0xC01BF77C` | `0xE1202..0xE1282` (129 words) | 10, 14, 15, 16, 22, 23, 24 | fields of one packed word |
| `0xC01BF77C`, `0xC01BC5C0` | 130 words; `0xC1B4B..0xC1B4D` | 6 (value 127 keeps them, others zero them) | gate |
| `0xC01BC5C0` | `0xC1B4B`, `0xC1B4C`, `0xC1B4D`, `0xC1B4E` | 33, 34, 38, 32 | one scalar each; 10 flips the sign of `0xC1B4B` |
| `0xC01BD218` | `0xC1B49`, `0xC1B4A` | 12 | float flags |

A 129-word run is one word per MIDI key plus one (inferred from the length). Bytes 8, 9, 18, 19, 20, 28, 29, 30, 82..84 and 88 changed no word here.

## The per-key table of bytes 79..88 (OQ77)

Checked 2026-12-22, OS v1.66, `tools/sty_env_table.py` (law in `predict`, firmware check in the module docstring). Reader `0xC01BBE4C` sends 129 words to `0xB16C2`, one per key index `k`. Each of the three byte groups is a curve through keys 40, 64 and 88, rounded down.

| Table byte | From | Law |
|---|---|---|
| 3 (top) | bytes 85, 86, 87 | `n - 64`, extrapolated past keys 40 and 88; the offset from the key-64 value saturates at -128..127 |
| 2 | bytes 82, 83, 84 when byte 88 is set, else 0 | `n`, held flat outside keys 40..88, minus 64 |
| 1 | bytes 79, 80, 81 | `n`, held flat outside keys 40..88, minus the largest of the three |

Tag: VERIFIED (run), 38,696 of 38,700 words over 300 random field sets; 4 differ by one.

### The PNO core 2 reader (LLE, a voice playing)

Checked 2026-12-22, OS v1.66, `lle_engine_run` with the factory program "12dB Sweep" in the EEPROM (`tools/arm_program_load.build_image`), one note, `--master-clock --synth-tap --rwatch pno2:0xB16C2:387`. That program uses no sample, so the table is zero; `--dsp-message 1400:2:1:ADDR:VALUE` writes one entry before the key (`ADDR` = `0x28800000 + 4 w` for DM word `w`).

| Item | Observed | Tag |
|---|---|---|
| Reader | note-on code of PNO core 2, load at pc `0x1204bc` | EMPIRICAL (run) |
| Index | `0xB16C2 + key + 3` (keys 36, 60, 64, 84, 108); `+ 4` at key 60 with "3 Vlns Mellotron", so the offset depends on the program | EMPIRICAL (run) |
| Byte 3 (`x`) | picks the position in another table at `0xB10D6`: `floor(x + (64 - x) w)`, `w` from velocity (load at pc `0x1204f3`) | EMPIRICAL (run), 5 values of `x`, 3 velocities |
| Weight `w` | 0 at velocity 1, 0.25 at 64, at its top by 120; not linear, no formula fitted (table below) | EMPIRICAL (run) |
| Bytes 2 and 1 | stored in the voice record as `value / 128`; their consumer was not traced | static reading |

With `x = -64` on key 60 (position relative to `0xB10D6`):

| Velocity | 10 | 32 | 48 | 64 | 80 | 96 | 112 | 120 | 126 |
|---|---|---|---|---|---|---|---|---|---|
| Position | -62 | -56 | -47 | -32 | -6 | 25 | 56 | 63 | 63 |

So byte 3 (`sty` bytes 85..87) is where a key starts at low velocity, and full velocity reaches the top of the table whatever the byte says. It is a per-key velocity floor, **not** a decay, attack or release time as this note first assumed. What the looked-up value scales is not traced. Each run had a second load that behaved as `x = 0`; which voice makes it is not traced. ORG cores 1 and 2 were not traced.

### The key-range words of bytes 43..75 (LLE, a voice playing)

Checked 2026-12-22, same setup as above, with `--wwatch pno2:0x90000:0x60000` to find where the note-on code stores, and `--probe pno2:0xE06E9:8` to read it back. At key 60 the same PNO core 2 code loads `0xB13FB` (index words of bytes 26, 27), `0xB1D0D` (`0xB1CCE` + 63) and five words from `0xB1D8E` at a stride of 129 (the float words of bytes 43, 55, 67, 89). It loads none of `0xE1202..0xE1282` or `0xC1B49..0xC1B4E`, and ORG cores 1 and 2 load none of any of these windows. This is one program without a sample, so a sample voice may read more.

The word at `0xB1CCE + k` holds two 16-bit floats (`sty` bytes 47, 59, 71 are the low half and 51, 63, 75 the high half, per key range: [data/sty-send-map.csv](data/sty-send-map.csv)). The code blends them by the velocity weight, on the raw bits of the 32-bit floats, so the result runs roughly geometrically from the low half to the high half. It stores `(blend - 1) * f` at `0xE06EF`, where `f` is the high half of the word at `0xB1D8E`.

Test: write both words before the key (`f` = 1.0), read `0xE06EF`, add 1.

| Low half, high half | Velocity 1 | 64 | 96 | 127 |
|---|---|---|---|---|
| 2.0, 6.0 | 2.0 | 2.75 | 4.17 | 6.0 |
| 6.0, 2.0 | - | 4.5 | - | 2.0 |

EMPIRICAL (run). On the float bits, 2.75 is weight 0.25 and 4.17 is 0.695, the same weights as the byte 3 table above. So each pair is a value at zero velocity and a value at full velocity. Which sound parameter `blend` and `f` scale is not traced: `--rwatch` on `0xE06EF` (and on `0xE070D`, the same field one stride up) lists no load in this program, over a note held and released (3,000 ticks). With a sample loaded it is read (next section).

### With the sample loaded (LLE, `--sample-sty`)

Checked 2026-12-22, OS v1.66, `lle_engine_run` with the factory program "Mellotron Voices" in the EEPROM and the factory sample "Carina Accordion 1", `--sample FILE --sample-sty --note-on 2000:60:100 --master-clock --synth-tap`. `--sample` alone loads the sample with the firmware's loader but leaves the tables zero. `--sample-sty` then calls the apply routine `0xC01C1ACC` and the eight sender routines (`crates/nord-lle/src/sample_sty.rs`); what schedules them on the board is not traced, so this is a stand-in.

Every traced table then has a reader on PNO core 2, and none on ORG cores 1 or 2:

| Words | Load at pc | How often in one note | Tag |
|---|---|---|---|
| `0xB13BC`, `0xB16C2`, `0xB1CCE`, `0xB1D4F` | `0x1204bc..0x120590` | once, at note on | EMPIRICAL (run) |
| scalars `0xC1B49..0xC1B4E` | `0x124bad..0x124be7` | once | EMPIRICAL (run) |
| `0xE1202 + key + 4` | `0x124ced` | 538 loads | EMPIRICAL (run) |
| `0xE06EF`, `(blend - 1) * f` of bytes 47..75 | `0x124ede..0x124ef9` | 900 loads in 1,000 ticks, each site | EMPIRICAL (run) |

The loads were listed with `--rwatch CORE:ADDR:LEN` (one window per core and run, so one run per window, with the same window on `pno2`, `org1` and `org2`): `0xB13BC:129`, `0xB16C2:129`, `0xB1CCE:773`, `0xE1202:129` and `0xC1B49:6` over `--ticks 2600`; `pno2:0xE06EF:1` over `--ticks 3000 --note-off 2600:60`.

So the blended value feeds a multiply-accumulate routine that runs about once per DSP pass. What that routine does is not established: PNO core 2 is silent for a sample voice in this setup, so its effect cannot be heard or measured.

The packed word at `0xE1202 + k` ([data/sty-send-map.csv](data/sty-send-map.csv); DSP use is a static reading of the code at `0x124ced`):

| Bits | From `sty` bytes | DSP use |
|---|---|---|
| 16..31 | 22, 23, 24 (per key range) | unsigned, / 65536 |
| 8..15 | none of the bytes probed | unsigned, / 256 |
| 0..7 (signed) | 14, 15, 16 (per key range); a nonzero byte 10 flips the sign | magnitude scaled by about 4.7e-4, its sign copied onto another term |

No sound parameter is named for any of these.

Bytes 79..84 stay open. Factory data (`tools/sty_env_score.py`, 213 layers): the stored Amp release equals byte 79 in 137 layers and the largest of 79..81 in 138, so these do not separate the two, and `SampleStyle` is unchanged. Attack knob 0 with byte 88 clear is stored by 173. The stored Amp decay is none of bytes 85..87 in any of the 101 layers whose bytes are not all 127, which agrees with the velocity reading. The engine does not model the table.
