# Native core against the LLE in full sound, over the factory programs

- **Checked:** 2026-12-22 (branch from `main` at `fc1f50cd`, merged up to `fa69994f`: 912 native renders byte-identical after the last merge; 60 oracle renders byte-identical at `d67a3382`, and no oracle file changed after it), OS v1.66, release build.
- **Sources (local, never committed):** `Nord Stage 4 Factory Restore RevK v1.66.ns4b`; OS v1.66 images (section 6); `tools/lle_full_census.py`, `tools/lle_census_metrics.py`, `tools/lle_controller_laws.py`, `lle_census_native`, `lle_engine_run`. Data (numbers and program names only, D20, D128): [native-vs-lle-full-sound.csv](data/native-vs-lle-full-sound.csv) (384 programs, ranked), [native-vs-lle-controllers.csv](data/native-vs-lle-controllers.csv).
- **Question:** where does the native default differ most from the LLE in full sound (level, third-octave colour, tail, stereo width), per program and engine, and do the controller laws match?

Tags follow `.agents/rules/provenance-in-code.md`. Every number here is **EMPIRICAL**: one deterministic run of this harness. The oracle is not the instrument, and section 3 lists where it is not trustworthy.

This adds what [lle-program-census-384](lle-program-census-384.md) lacked: that run compared 33 organ programs and had no synth or piano number.

## 1. Short answer

1. **383 of 384 programs ran; 372 give a comparison.** 5 are silent on both sides, 5 only in the oracle, 1 only natively, 1 has no sample zone for the note.
2. **The sources differ before any effect runs.** With effects off, synth and organ are already 10.8 and 10.6 dB apart in median third-octave colour. Programs whose only effect is a reverb (59) have a median effect share of 0.0 dB level, 0.3 dB colour, -0.1 dB tail and -0.3 dB width; 5 of the 59 are over a limit.
3. **The effects are not cleared.** Of the 244 non-piano programs in a `sources` group with a dry render, 122 also have an effect share over a limit (section 4.4). This census cannot tell an effect fault from a matching effect fed a different source, so no FX fault is attributed and no core code changes. Where the dry render is within limits, effects run and the oracle is not the piano one, 8 of 10 programs stay within limits (`Vox DC5` and `Vintage Vox J3` are just over).
   **Absolute level is not tested:** level is relative to the median dry gap, so a constant bus or master level error would not show.
4. **The master compressor is off in all 384 factory programs.** This census says nothing about it.
5. **Volume, swell and soft pedal gaps already have opt-in fixes** (section 5). Turning them on by default is the owner's decision (D22).

## 2. Method

| Item | Value |
|---|---|
| Note | 60, velocity 100, on at ARM tick 1,500 (62.5 ms), off at 9,500 (396 ms), 14,000 ticks (583 ms) |
| Native | `lle_census_native`: the default `FirmwareOptions`, at the LLE host rate 43,402.34 Hz |
| Oracle, piano only | assumed routing, chips SMP and FX, `--smp-bus-tap` (unity stand-in, **ASSUMED** level) |
| Oracle, all others | `--fx-routing firmware --master-clock`, chips PNO, ORG, FX, plus SY for a sample layer; it carries no piano (`Felt Upright` reaches the host with peak 0) |
| Mixed programs with a piano | compared with the native render without its piano |
| Organ | `CC 4 = 127` before the note (the oracle boots with the swell pedal at 100) |
| Leslie | `NS4_LLE_FIR_ACCEL=1` (D304) |
| Sounds | one sample and one piano per program (the harness binds one of each) |
| Reverb | `--fx-reverb` = `kRvbType` of the first layer with reverb (synth, piano, organ); **ASSUMED** to stand for all layers |
| Wet and dry | dry has every per-layer effect and the master compressor off; **effect share** = (native wet minus dry) minus (oracle wet minus dry) |

Gaps are native minus oracle.

| Metric | Definition | Limit (**ASSUMED**, one score unit) |
|---|---|---|
| Level | RMS of both channels, 30 ms after note on to note off; relative to the median dry gap of the same oracle setup (firmware routing +10.55 dB, piano +8.5 dB), because the oracle's absolute scale is unknown | 3 dB |
| Colour | mean absolute third-octave gap, 31 Hz to 16 kHz, over bands within 45 dB of the oracle's strongest; `colour9` stops below 9 kHz | 4 dB |
| Tail | level from 20 ms after note off to the end, relative to the held level, floor -80 dB | 10 dB |
| Width | side over mid; anything under -30 dB reads as mono | 10 dB |

Group rule (triage, **ASSUMED**): an oracle limit first; else `sources` when the dry render is already over a limit; else `effects`; else `within limits`.

## 3. Where the oracle is not trustworthy

The runs of this note predate the SY flip of 2026-12-22 ([sy-pitch-sport3](sy-pitch-sport3.md) s8): the SY half of the "Timing of the SY and SMP rings" row and the fixed pitch entry row no longer hold for a new run, and the layer octave now reaches the pitch entry (the stand-in sample data still does not follow it). The tables were not re-measured.

| Limit | Effect on the tables | Evidence |
|---|---|---|
| Sample layer with a non-zero octave: the oracle plays another pitch than the program asks | 39 programs, own group, not attributed | Sample-only dry colour median 27.1 dB (negative octave, 4), 11.3 dB (positive, 14), 5.6 dB (zero, 35). `Upright Bass` (octave -1): native 131 Hz, oracle two octaves above with the fixed pitch entry, one above with `--sy-pitch-link`. Synth layers show no split |
| Fixed sample pitch entry does not bend | controller script uses `--sy-pitch-link` for sample programs | `Mm-Oh Choir Whl` bend: 0 cents without, +204 with (native +208) |
| Piano release | piano tail gaps are not attributable | the oracle level rises after note off (`Felt Upright`: -28 to -22 dBFS) |
| Piano tap is a unity stand-in | level-dependent effects (wah, compressor, amp) on piano are not trustworthy | section 2 |
| 9 to 18 kHz on the firmware routing | synth, organ and sample colour medians include it: native is 26, 26 and 22 dB under the oracle there, piano (assumed routing) 0 dB. Not attributed: missing native treble or harness images. Read `colour9` beside `colour` | `B3 Reggae` dry: the oracle's 8 kHz band is 29 dB under its total, native's 99 dB under |
| Timing of the SY and SMP rings | half of their frames are dropped | [lle-fx-routing](lle-fx-routing.md) s5, s6 (**ASSUMED** there) |
| Stand-in sample | a second multisample in a program is not played | flag `sample_stand_in` |
| Oracle host scale unknown | level is relative; a constant bus or master error is invisible | section 2 |
| Effect share where the dry render already differs | cannot be attributed to an effect fault: level-dependent and filtering effects see another input | section 4.4 |

## 4. Results

Rerun the tables with `tools/lle_census_metrics.py report --csv docs/research/data/native-vs-lle-full-sound.csv --top 12`. The CSV holds every program ranked by its worst metric over the limit, with level, colour, tail and width for the effects-on render (`wet_*`), the effects-off render (`dry_*`) and the effect share (`fx_*`).

A `sources` group means only that the effects-off render is already over a limit. It does **not** mean the effects match.

### 4.1 By group (medians of the effects-on gaps)

| Group | Programs | Level dB | Colour dB | colour9 dB | Tail dB | Width dB | Effect share also over a limit | Where it is tracked |
|---|---:|---:|---:|---:|---:|---:|---:|---|
| sources: synth | 115 | -1.8 | 10.8 | 7.7 | -0.9 | -0.7 | 66 of 114 | bean `ns4-fsy1` |
| sources: piano | 67 | -0.3 | 3.8 | 3.8 | -10.0 | -0.1 | 29 of 65 (piano tap) | bean `ns4-fsp1` |
| sources: piano+synth | 43 | +1.1 | 10.8 | 8.7 | -0.8 | -2.7 | 30 of 43 | `ns4-fsy1` |
| oracle limit: sample octave | 39 | 0.0 | 12.6 | 11.9 | -2.5 | -1.2 | 19 of 39 | bean `ns4-fsm1` |
| sources: sample | 30 | +0.1 | 6.6 | 4.3 | -2.9 | 0.0 | 6 of 30 | `ns4-fsm1` |
| sources: organ | 20 | +2.4 | 10.6 | 9.3 | +1.4 | -1.1 | 6 of 20 | bean `ns4-fso1` |
| sources: other engine mixes | 36 | | | | | | 14 of 36 | the beans above |
| within limits | 12 | -0.6 | 2.8 | 2.6 | -4.3 | +0.1 | 0 of 11 | |
| effects | 10 | -0.8 | 6.5 | 6.5 | -8.8 | -1.7 | 7 of 10 | section 4.3 |
| silent or failed | 12 | | | | | | | 5 both, 5 oracle only, `EP Steps` native only (both near -90 dBFS), `OD Rock Bass` no zone |

### 4.2 Large gaps per engine, effects on and off

A large gap with effects on and a small one with effects off is not an engine gap.

| Engine | Program | Metric | Effects on dB | Effects off dB |
|---|---|---|---:|---:|
| synth | Dramatic Opening (D) | level | -44.8 | -47.8 |
| synth | TapePiano AT (C, synth layer) | level | -22.6 | -40.0 |
| synth | Glow Chords Whl (D) | level | -32.8 | -34.0 |
| synth | 70s CP Strings (D, synth layer) | level | -32.1 | -28.7 |
| synth | Super Org Punch (D) | level | -30.1 | -28.4 |
| synth | Scream Lead AT (F) | colour | 27.9 | 38.8 |
| synth | Scream Lead AT (F) | level | +12.6 | -4.9 |
| synth | Synth Clarinet (F) | colour | 37.0 | 36.5 |
| organ | Tiny Transistor (A) | colour | 8.4 | 22.2 |
| organ | B3 Dual Samba (B) | colour | 18.8 | 20.0 |
| organ | Windhoek B3 II (D) | colour | 22.1 | 5.7 |
| organ | Windhoek B3 II (D) | level | +8.5 | +3.4 |
| sample | Wind Section 1 (B) | colour | 22.1 | 22.0 |
| sample | Jazz Guitar II (A) | colour | 23.2 | 7.8 |
| sample | Vintage Strings (F) | level | +17.4 | -2.2 |
| piano | Classic Wah Clav (A, piano tap) | colour | 18.1 | 0.7 |
| piano | Amped Phase Clav (D, piano tap) | level | -15.0 | -9.1 |

### 4.3 What the effects add, one effect kind at a time

Median effect share over the programs with one effect kind, and how many of them have a share over a limit.

| Only effect | Programs | Level dB | Colour dB | Tail dB | Width dB | Over a limit |
|---|---:|---:|---:|---:|---:|---:|
| reverb | 59 | 0.0 | 0.3 | -0.1 | -0.3 | 5 |
| amp / EQ | 5 | +1.8 | 2.4 | -0.2 | 0.0 | 1 |
| delay | 3 | +0.3 | 0.4 | 0.0 | 0.0 | 2 |
| mod 2 | 2 | -1.5 | 2.3 | -5.9 | +2.0 | 1 |
| compressor | 1 | 0.0 | 0.0 | 0.0 | 0.0 | 0 |

The two organ programs in the `effects` group are `Vox DC5` (colour 4.7 dB) and `Vintage Vox J3` (tail -11.0 dB, width -8.0 dB). On the second, the oracle holds about 25 ms more energy after note off; it runs mod 2, delay and reverb together. No change follows from one program.

### 4.4 Open effect candidates

The largest effect shares among non-piano `sources` programs. None is attributed (bean `ns4-ffx1`).

| Program | Metric | Effect share dB | Effects off gap dB | Effects |
|---|---|---:|---:|---|
| Vintage Strings (F, stand-in sample) | level | +19.4 | -2.2 | mod 2, amp, comp, delay, reverb on three sample layers |
| Scream Lead AT (F) | level | +17.4 | -4.9 | amp, delay, reverb |
| TapePiano AT (C) | level | +17.4 | -40.0 | synth amp |
| Jazz Guitar II (A) | colour | 17.2 | 7.8 | mod 1, mod 2, amp, delay, reverb |
| Tiny Transistor (A) | colour | 17.0 | 22.2 | organ mod 2, amp, reverb |
| Dance Lead (C) | level | +16.1 | -24.1 | mod 1, amp, delay, reverb |

## 5. Controller laws

Six programs (organ B3 and Vox, synth two, sample, piano). Each value is the change against the same program without the controller, on each side by itself. `native fw` adds `--firmware-volume-law --firmware-swell-law --firmware-bend-law --firmware-pedal-cc64 --firmware-piano-soft-pedal`.

| Controller | Oracle | Native default | Native fw | Reading |
|---|---|---|---|---|
| `CC 7` 100 / 64 / 32 | -5.1 / -12.5 / -23.9 dB (piano -5.1 / -12.2 / -22.4) | -2.1 / -6.0 / -12.0 | -5.2 / -12.5 / -24.0 | fw matches; default is half the oracle's dB |
| `CC 4` 100 / 64 / 32, Vox | -4.2 / -11.9 / -23.9 (against 127) | -2.1 / -6.0 / -12.0 | -4.2 / -11.9 / -23.9 | fw matches |
| `CC 4`, B3 | -3.9 / -10.7 / -18.3 | -1.8 / -5.1 / -9.7 | -3.9 / -10.7 / -17.8 | fw matches; swell does act on B3 in the full system |
| `CC 4`, synth, sample, piano | 0.0 | 0.0 | 0.0 | match |
| `CC 11` | 0.0 | 0.0 | 0.0 | ignored on both sides |
| `CC 67`, piano | -4.2 dB | -4.7 | -4.7 | close |
| Bend, synth and sample | +199 to +204 / -201 to -208 cents | +200 to +208 / -197 to -208 | +199 to +207 | match |
| Bend, organ and piano | 0 | 0 | 0 | match |
| `CC 64`, synth and sample (tail change) | +10.8 to +14.1 dB (held) | -2.5 to 0.0 | -2.5 to 0.0 | synth notes are not held natively: bean `ns4-zyx9` |
| `CC 64` / `CC 66`, piano | -2.0 / -3.2 dB | +12.1 / +12.1 | same | not comparable (piano release, section 3) |

## 6. Rerun

Build the image directory `DIR` (never committed):

```bash
target/release/ns4 inspect OS-CONTAINER --verify --unpack target/fw_unpacked
uv run python -I tools/ns4_dsp_images.py target/fw_unpacked/bank0_CODE.bin --out DIR/img
uv run python tools/ns4_dsp_ldr.py DIR/img/dsp_image_0_FX.bin --sram DIR/FX    # also 1_PNO, 2_ORG
uv run python tools/ns4_dsp_raw.py DIR/img/dsp_image_3_SY1SY2.bin --sram DIR/SY/core1_sram.bin
uv run python tools/ns4_dsp_raw.py DIR/img/dsp_image_4_SMP.bin --sram DIR/SMP/core1_sram.bin
cp target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin DIR/arm/
# DIR/arm/eeprom.bin: arm_screens.py boot, then arm_store.py store
```

Then:

```bash
cargo build --release -p nord-tools --bin lle_census_native --bin lle_engine_run
uv run python tools/lle_full_census.py run --work W --lle-dir DIR --backup BK.ns4b --jobs 4
uv run python tools/lle_census_metrics.py measure --work W --out docs/research/data/native-vs-lle-full-sound.csv
uv run python tools/lle_controller_laws.py --work C --lle-dir DIR --backup BK.ns4b --programs list.txt --out docs/research/data/native-vs-lle-controllers.csv
```

`W` and `C` hold vendor-derived audio; keep them out of the repository. The census is about 760 oracle runs of 70 to 90 s each, roughly 4.5 hours on 4 cores; the controllers add about 100 runs. Finished runs are skipped. `--bend TICK:VALUE` and `--smp-bus-tap` are new `lle_engine_run` options, and `--sample` now combines with `--fx-reverb`.

## Implications

- The sources need work, synth first: level, colour, unison width and the sustain pedal.
- The effect candidates of section 4.4 need a test that feeds one signal into both FX chains.
- A default flip of the volume and swell laws would remove up to 12 dB of controller gap. It changes the default sound, so it waits for the owner.
- This data neither supports nor rules out a change in the FX, bus or master level path.

## Follow-ups

- Effect shares of section 4.4: tested with the same input in both chains, [fx-same-input](fx-same-input.md). Most are the sources' doing.
- Make the oracle's sample binding follow the layer octave, then measure the 39 programs (bean `ns4-fsm1`).
- Attribute the 9 to 18 kHz difference of the firmware routing.
- A piano oracle with a working release and a real post stage (bean `ns4-fsp1`).
- Two programs with reverb on several layers may use different types per layer; the oracle gets one.
