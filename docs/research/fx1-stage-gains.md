# FX1 stage gains: the two per-bus words behind the 0.151, and what they do to the organ-piano spread

- **Checked:** 2026-12-21
- **Sources (local, never committed):** OS v1.66 (`Update Nord Stage 4 OS v1.66.zip`, container at `0x79CB30`, fnv1a64 `5fd75f195e3671be`), DSP images (`ns4_dsp_images.py`, `ns4_dsp_ldr.py --sram`, `ns4_dsp_raw.py --sram`), factory bank `Nord Stage 4 Factory Restore RevK v1.66.ns4b`, per-program EEPROM and boot log (`make_program_eeprom.py`, `arm_bulk_tables.py capture --eeprom`), `lle_engine_run`, `sharc-org`, `ns4 render-patch`. New tools: `tools/fx1_bus_gains.py`, `tools/lle_fx1_census.py`. Data: [lle-fx1-census.csv](data/lle-fx1-census.csv) (numbers only). No hardware clip.
- **Question:** which gain stages sit between an engine output and the DAC, what is the 0.811 factor of FX1, and how much of the ~25 dB piano / organ spread does each stage explain?

Tags per `.agents/rules/provenance-in-code.md`. No native default, render or `render_hash` changed; no flag added.

## 1. Short answer

| # | Finding | Tag |
|---|---|---|
| 1 | **FX1 multiplies every input bus by two words the ARM writes at boot** (FX core 1 records `0..9` at `DM(0xC2780 + 15 i)`, two records per bus). Synth buses: `0.25 x 3.25` = 0.8125 (-1.80 dB). SMP (piano) buses: `1.14 x 2.5` = 2.85 (+9.10 dB). The image holds 1.0, which is why the earlier `sharc-org` run read unity. | VERIFIED (boot log of six programs, runs s3) |
| 2 | **The 0.811 "start-up factor" is finding 1.** `0.1513 = 0.1866 x 0.8125` (0.1516). There is no fade-in or start-up volume factor. | VERIFIED |
| 3 | **The layer fader `(v / 127)^2` appears once**: in record 7 (B3 Old Forest: `3.25 x (68/127)^2` = 0.93174) or after the bus (the synth census programs, record 7 = 3.25). | VERIFIED (19 programs, 0.0005 dB) |
| 4 | SMP pair A (serial slots 0, 1) feeds bus `0xC0470` and pair B (slots 2, 3) bus `0xC0478`, both at 2.85 and both to the master output at that gain (no extra pair weight). The two frames of a block read 0.7194 and 0.2797 of it in this steady-state run, together 1.00. Which piano layer each pair carries is not traced. | VERIFIED (run), meaning open |
| 5 | **The start-up volume word `DM(0xB6518)` is never written by the boot or by MIDI CC7 / CC11.** It is 0 (muted) until `--volume` injects the message of the panel volume event. | VERIFIED (negative: boot logs, one run each of CC7 127 / 64 and CC11 64); source open |
| 6 | **FX1 does not explain the organ / piano spread; it widens it.** The piano words add +9.10 dB to the `--firmware-piano-chain` reading, which was already over the clips. | arithmetic on EMPIRICAL clip readings |
| 7 | The LLE harness feeds the organ lane (PNO core 1) into the **synth layer A** slot of the first 2D block, so organ FX1 out in the LLE follows the synth fader, and is silent when the synth section is off. **Update 2026-12-22 ([organ-fx1-bus](organ-fx1-bus.md)):** on hardware the organ takes no bus word; it enters on the ungated strip word `+0x68` at unity. | VERIFIED (harness, census organ rows); hardware answered in the update |

## 2. Stages from engine output to DAC

Amplitude, layer fader 127, master volume 127.

| Stage | Synth voice | SMP pair (piano) | Organ lane | Tag |
|---|---|---|---|---|
| Per-bus words (records `i` and `i + 5`) | -1.80 dB | +9.10 dB | unknown bus (LLE: synth A, -1.80 dB x synth fader) | VERIFIED / open |
| Layer fader `(v / 127)^2` | 0 dB | 0 dB (ASSUMED on records `5, 6`) | 0 dB in FX1; applied in PNO core 1 (`1.6 x 1.3`, D189) | VERIFIED (synth) |
| FX stage chain | not installed in the LLE (null stubs, [lle-fx-stage-install](lle-fx-stage-install.md)) | same | same | open (OQ68) |
| `DM(0xB6518)` `(volume / 127)^2 x taper` | 0 dB | 0 dB | 0 dB | VERIFIED (D48); start-up event open |
| `DM(0xB6519)` | 0 dB (reads 1.0) | 0 dB | 0 dB | VERIFIED (run) |
| `DM(0xB651A)` 0.1866 | -14.58 dB | -14.58 dB | -14.58 dB | VERIFIED (D39) |
| DAC `fix(clip(2 x, 0.999))` | +6.02 dB | +6.02 dB | +6.02 dB | VERIFIED (D39, D338) |
| **Net, voice to DAC** | **-10.36 dB** (0.3032) | **+0.54 dB** (1.064) | open | |
| Analog output stage | not in firmware | | | hardware clip |

**Caveat on the piano column.** The SMP ring peaks at 1.517 for a velocity 100 C4 ([piano-receiver-scale](piano-receiver-scale.md) s2). Times 1.064 is 1.61, past the DAC clip. Either the ring does not enter FX1 at the scale assumed there, the SMP post stage holds a level we have not set, or a later stage attenuates. The SMP path was not run in the engine: the SMP output gate closes in the harness ([golden-audio](golden-audio.md) s17), and `lle_engine_run --library` gave silence for White Grand.

**Correction 2026-12-22 ([organ-fx1-bus](organ-fx1-bus.md) s4):** the 1.517 peak is wrong. It used the level words 0.4506 and 0.4454 as voice gains, so it left out the hold gain 0.21875, and it counted the second voice, which the SMP mutes. The measured ring peak of that stroke is 0.138, which reads 0.147 of the DAC. Nothing clips. The organ column above is also answered: unity, no per-bus word.

## 3. Evidence

Bus gain by injection (`fx1_bus_gains.py`, 2,000 passes, constant 0.25 on one input pair):

| Input | Bus, image rows | Bus, ARM rows | Output, image rows | Output, ARM rows |
|---|---|---|---|---|
| synth A, B, C (2D block words +0, +8, +16) | 0.9999 | 0.8124 | -0.1866 | -0.1516 |
| SMP pair A (slots 0, 1, both frames) | 0.9999 | 2.8497 | -0.1869 | -0.5325 |
| SMP pair B (slots 2, 3, both frames) | 0.9999 | 2.8497 | -0.1869 | -0.5325 |

Slots 4 to 9 reach neither SMP bus nor the master output.

Causal pokes in the engine (Smooth Lead, `--dsp-message` on the record words; bus `DM(0xC0458)` over lane `DM(0xC01BC)` = 0.449018):

| Record 2 | Record 7 | Bus peak | Ratio |
|---|---|---|---|
| 0.25 | 3.25 | 0.365425 | 0.8138 |
| 0.5 | 3.25 | 0.730850 | x2.000 |
| 0.25 | 1.0 | 0.112440 | 0.2504 |
| 1.0 | 3.25 | 1.461700 | 3.255 |
| 1.0 | 1.0 | 0.449761 | 1.002 |

The probe ratios (0.8138) and the census ratios (0.81248) differ in the third digit because these runs probe 8 words and the census 2 (peaks over different words).

## 4. Same-program census, FX1 out

`lle_fx1_census.py`: 28 synth programs (synth section only, layer A only, no arp) and 8 organ programs, note 60 velocity 100, one run each. 19 synth programs sounded (the other 9 have a silent PNO core 2 lane).

| Measure | Result | Tag |
|---|---|---|
| Bus over lane, all 27 sounding rows | 0.812471 to 0.812487 | VERIFIED |
| Output over `bus x 0.1866`, 19 synth rows | equals the program's `(v / 127)^2` within 0.0005 dB | VERIFIED |
| LLE DAC peak (`2 x` FX1 out) over native peak | median -3.8 dB, SD 9.1 dB, -17.9 to +21.0 dB over the same window on both sides (native at `main` with the firmware reverb default, #1027) | EMPIRICAL |
| Organ rows | lane sounds; output 0 on 6 of 8 (synth section off), non-zero on 2 | VERIFIED (harness) |

The synth spread against the native render is **not** an FX1 effect: FX1 is exact per program. It holds the voice differences, the `--synth-tap` stand-in mix (ASSUMED, `lle-engine.md`), and the program FX that the native render runs and the LLE stages do not.

**Piano.** No same-program LLE run exists (s2 caveat). The injection of s3 is the FX1 measurement for piano.

## 5. The organ / piano spread

The 25 dB is the clip reading of D49 under `1.6 x 0.3732` (organ, B3 -15.4 dB, Vox -14.0 dB) and `0.7464` (piano, Velvet Grand +12.3 / +10.0 dB). The piano chain assumed FX1 unity on the four SMP words.

| Stage | Piano change to that chain | Organ change | Spread after it |
|---|---|---|---|
| Master word, volume, DAC | 0 (already in both) | 0 | 25 dB |
| Per-bus words | +9.10 dB | unknown | |
| Organ on a synth bus (LLE wiring only) | - | -1.80 dB | |
| **Net** | **+9.10 dB** | 0 or -1.80 dB | **about 34 to 36 dB** |

So none of the 25 dB is explained by FX1, the fader, the master or the DAC. Candidates outside this note: the organ's real FX1 bus and its words, the SMP voice gain slew (0.21875, -13.2 dB, opt-in, D72), the SMP ring to FX1 scale, and the clips themselves. A hardware clip decides (OQ24, OQ86).

## 6. Reproduce

```bash
# images in target/lle/img as in golden-audio.md (FX, PNO, ORG by ns4_dsp_ldr.py, SY, SMP by ns4_dsp_raw.py)
cargo build --release -p nord-core --bin ns4
cargo build --release -p nord-sharc -p nord-tools --bins
uv run python tools/fx1_bus_gains.py target/lle/img/FX/core1_sram.bin
uv run python tools/fx1_bus_gains.py - --boot-log target/lle_fx1/Bank_A_Smooth_Lead/bulk/boot_log.jsonl
uv run --with unicorn --with numpy python tools/lle_fx1_census.py run --work target/lle_fx1 \
  --images target/lle/img --eeprom target/oled/eeprom.bin --unpacked target/fw_unpacked \
  --backup ".reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b" --bin target/release \
  --synth 28 --organ 8 --csv docs/research/data/lle-fx1-census.csv
# volume word without a volume event: lle_engine_run ... --probe fx1:0xB6518:3 --cc 3000:7:127
```

## Implications

- Compare a synth lane with a native render after `(v / 127)^2 x 0.3032` (`level_chain.rs`), not after 0.3026 by coincidence of one run: the factor is now known per stage.
- `level_chain.rs` no longer says the native piano default is within 1 dB of the ring through FX1. Through the SMP words it was read as 11.8 dB under, past the DAC clip; corrected 2026-12-22: per level word, hold gain included, the chain with the SMP words is 1.45 dB under the native default and does not clip ([organ-fx1-bus](organ-fx1-bus.md) s4). The default is not changed.
- The master-fade reading of [core-vs-lle-audio](core-vs-lle-audio.md) s4 and `lle4-live-audio.md` s3 is superseded by finding 2.

## Follow-ups

1. Trace which FX1 input words PNO core 1 (organ) transmits to (L2 transmit descriptors), then read that bus's records.
2. Run the SMP post stage into FX1 in the engine (gate trigger, [golden-audio](golden-audio.md) s22) and repeat the census for piano.
3. Trace the sender of the panel volume event (knob ADC scan).
4. Hardware: one synth, organ and piano note at a known fader and master volume.
