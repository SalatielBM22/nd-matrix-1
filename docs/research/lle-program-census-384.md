# LLE program census: core versus LLE over the 384 factory programs, ranked

- **Checked:** 2026-12-21 (`main` @ `165d81b9`, OS v1.66, release build)
- **Sources (local, never committed):** `Nord Stage 4 Factory Restore RevK v1.66.ns4b` (3,143,490,731 bytes, downloaded in the cloud sandbox), OS update v1.66 (`.exe` container cut at `0x79CB30`, 4,037,080 bytes, fnv1a64 `5fd75f195e3671be` reproduced, [os-update-input](os-update-input.md)), golden image directory rebuilt as in [golden-audio](golden-audio.md) s2 (`ns4 inspect --unpack`, `ns4_dsp_images.py`, `ns4_dsp_ldr.py`, `ns4_dsp_raw.py`, `arm_screens.py boot` + `arm_store.py store` for the factory EEPROM, `arm_bulk_tables.py capture` for `boot_log.jsonl`), `lle_golden`, `ns4 render-patch`, `tools/lle_program_census.py` (new, `tools/tests/test_lle_program_census.py`), `tools/lle_parity_census.py`, `tools/compare_core_lle.py`. Data: [lle-program-census.csv](data/lle-program-census.csv) (535 rows, numbers and program names only, D20, D128). No audio, firmware bytes or samples are committed.
- **Question:** for as many of the 384 factory programs as the sandbox allows, one held note (60, velocity 100), how far is the native core (`crates/nord-core`) from the LLE (the firmware's own ARM and SHARC images, `crates/nord-lle`) in worst band, level, onset and decay, per engine type with FX on or off, which programs cannot be compared and why, and what carries the biggest gaps?

Tags follow `.agents/rules/provenance-in-code.md`: **EMPIRICAL** (one deterministic run of this harness), **ASSUMED** (a convention or a cause mapped from older notes, not proven per program). No audio default or core code is changed (D22).

## 1. Short answer

1. **All 384 programs were run through the LLE (`pno-key`); only 33 sound at the lane and can be compared.** All 33 hold an organ layer (23 organ-only, 10 organ plus sample, synth or piano). The other 351 are silent at the LLE: 161 synth or piano plus synth (the synth lane is not wired yet, [lle-parity-census](lle-parity-census.md) s5, OQ70, bean ns4-y6wg), 83 piano-only (needs the SMP bus tap and a per-program piano library, not run), 107 sample or piano plus sample or organ-plus-other (the PNO lane carries nothing for them). So **synth and piano have no core-versus-LLE number at all**, and no ranking over them exists until the LLE synth lane sounds. EMPIRICAL.
2. **Organ (33 programs, plain golden config): the LLE lane has almost nothing above 2 kHz.** Worst band LLE minus native: median 31.4 dB, max 54.8 dB (`B3 70s Rock`, high band 2 to 8 kHz); bands that carry the worst gap: air 17, high 13, sub 3. Lane level native minus LLE: median +6.3 dB, max +29.0 (`NS4 Palette`, a three-engine program). This is the finding of [lle-parity-census](lle-parity-census.md) item 3, now seen on 33 programs instead of 4. EMPIRICAL.
3. **The host gap is the missing FX and master, not the lane.** In the plain config the host is silent for 18 of 33 organ programs (FX stage chain not installed, ns4-xic0); for the other 15 the host is a median +28.9 dB (max +57.1) below native. With the opt-in stand-ins (`route`: FIR accelerator, core alias, strip transmit, FX install pump) all 27 sounding programs reach the host and the median host gap falls to +16.1 dB, lane +1.7 dB. EMPIRICAL.
4. **Decay is the one thing the stand-ins fix.** Release-slope delta (section 2) has a median of 74 dB in the plain config and 14 dB with `route` (the FIR accelerator restores the Leslie tail, [b3-leslie-fir-accel](b3-leslie-fir-accel.md)). Onset is not a gap: organ programs are within 2.5 ms (the metric steps by 2 ms). EMPIRICAL.
5. **Sample rows (97 compared, 16 silent) are not a parity claim:** the LLE binds one stand-in sample (Carina Accordion) for every layer, so the ranking by worst band (median 39.7 dB, max 91.2 dB in the air band) measures a different sample. They stay in the CSV (`sy-key`, config `sy`) and are not used for conclusions. ASSUMED stand-in.

## 2. Method

| Item | Value |
|---|---|
| Programs | all 384 entries of [program-ranking.csv](data/program-ranking.csv) (`entry`, `engines`) |
| LLE | `lle_golden --scenario pno-key --ticks 12000` for every program (organ and synth voices are PNO jobs); organ-containing programs a second time with the lane census stand-ins (`ROUTE_ENV`, config `route`); programs with a sample layer also `sy-key` (config `sy`, stand-in sample). The program is stored in the scenario EEPROM by `tools/make_program_eeprom.py`; volume 127 and note times as in the lane census |
| Native | `ns4 render-patch ENTRY --backup BK --note 60 --velocity 100 --frames 24000 --hold 12000` (default render) and `--firmware-all --firmware-routing` (`level_delta_lane_all_db`) |
| Metrics | `compare_core_lle.compare`: held window 0.0875 s after the first sound for 0.25 s, mono. **Worst band** = the one of sub, low, mid, high, air with the largest `abs(LLE minus native)` whose louder side is above -80 dB (floor ASSUMED: below it both renders are at the capture noise floor). **Level** = native minus LLE held RMS, at the lane tap (pno1 or sy) and at the host. **Onset** = LLE key-to-sound minus native, ms (2 ms frame). **Decay** = (native last release block minus first) minus (LLE last minus first), dB; crude, read it as a sign and an order of magnitude. **Engine** and **FX on** (any enabled of amp_eq, comp, delay, mod1, mod2, reverb in the sections the program uses, from `ns4_inspect.py --decode`) |
| Cause | mapped from [lle-parity-census](lle-parity-census.md) by engine and by what is audible (`cause_of`); a hypothesis for the group, not a per-program diagnosis (ASSUMED) |

Run: 384 programs, 535 LLE rows, about 55 minutes on 4 cores. Per-program chip images are shared by symlink; WAVs stay in the scratch directory.

## 3. Ranked table (organ, plain config, top 12 of 33)

Full ranking for all three configs and all silent programs: [lle-program-census.csv](data/lle-program-census.csv) (`rank` restarts per `scenario` and `config`). Band and level columns: dB.

| # | Program | Engine | FX on | Worst band (LLE minus native) | Lane level | Host level | Onset ms | Decay dB |
|---|---|---|---|---|---|---|---|---|
| 1 | B3 70s Rock (C) | organ | amp_eq reverb | high -54.8 | +11.1 | silent | -2.5 | 65 |
| 2 | Windhoek B3 II (D) | organ | amp_eq mod2 reverb | high -42.2 | +22.7 | +39.1 | -2.5 | 76 |
| 3 | B3 Shade (A) | organ | reverb | high -41.1 | +14.5 | silent | -2.5 | 77 |
| 4 | 90s Organ (F) | organ+synth | mod2 reverb | high -41.0 | +19.4 | +35.9 | -0.5 | 107 |
| 5 | B3 Old Forest (A) | organ+sample | amp_eq mod2 reverb | high -40.5 | +6.8 | +23.3 | -0.5 | 75 |
| 6 | Ready ta Scream (E) | organ | reverb | high -40.5 | +13.8 | silent | -2.5 | 67 |
| 7 | B3 Meditation II (F) | organ+sample | amp_eq reverb | air -38.7 | +7.4 | +28.9 | -0.5 | 86 |
| 8 | Vibra-Spin Whl (E) | organ+sample | amp_eq mod2 reverb | high -38.4 | +1.3 | +17.8 | -0.5 | 71 |
| 9 | Solo n Walk B3 (B) | organ | amp_eq comp reverb | high -38.2 | +14.7 | silent | -2.5 | 74 |
| 10 | B3 Bassline (B) | organ | reverb | air -37.7 | +9.8 | silent | -2.5 | 67 |
| 11 | Church Layer 1 (E) | organ+piano+synth | mod2 reverb | sub -36.3 | +18.1 | +34.5 | -0.5 | 87 |
| 12 | NS4 Palette (A) | organ+piano+sample | amp_eq reverb | sub -35.8 | +29.0 | +57.1 | -0.5 | 94 |

The row for B3 Old Forest (high -40.5 dB, lane +6.8, host +23.3) reproduces the lane census row to 0.1 dB (section 3 of [lle-parity-census](lle-parity-census.md)). Only 4 of the 384 programs have every FX block off, and none of them sounds at the LLE, so the FX on versus off split cannot be measured here: all 33 compared programs have FX on.

## 4. Grouped by cause, top three per engine type

| Engine type | Programs | In LLE comparison | Cause group (hypothesis, ASSUMED) | Top three gaps | Owner |
|---|---|---|---|---|---|
| Organ (B3, Vox, Farfisa, Pipe and layers) | 38 | 33 plain, 27 `route` | LLE lane lacks percussion partials, key click and vibrato sidebands above 2 kHz; host gap is the missing FX chain and master; Vox-type hosts silent when plain | plain: B3 70s Rock, Windhoek B3 II, B3 Shade. `route`: Ready ta Scream (air -53.2), B3 Bassline (air -51.0), B3 Shade (air -50.4) | ns4-7hud, ns4-xic0, ns4-f9dk |
| Synth (Analog, FM, Wavetable) | 116 synth plus 45 piano+synth | 0 | LLE synth lane silent: the step from the voice record to the tap is missing (OQ70). The Analog, FM and Wavetable split is moot: none sounds | no gap measurable. Loudest native programs left unmeasured: Dyn FM Keys (-8.7 dBFS), Big Analog Pluck (-10.8), Circus Box (-10.9) | ns4-y6wg |
| Piano | 83 piano-only (plus 45 with synth, 22 with sample) | 0 | SMP lane needs the bus tap stand-in and the program's own `.npno` (about 148 MB each); not run here | none. Loudest native: Phased Out Wurly (-3.3 dBFS), Dyno Stone Mk I (-5.1), Cool Vibe Mk I (-5.5) | ns4-d83b |
| Sample | 80 sample-only (plus 33 mixed) | 97 on `sy-key`, stand-in sample only | one stand-in sample for every layer; layers B and C stay silent (16 programs silent on `sy-key`) | not meaningful: Helium Whl (air +91.2), Stereo AnaStr II (air +90.0), Calm Before Whl (air +76.9) are sample mismatch | ns4-jejc |

FX: the existing slot-level evidence ([lle-parity-census](lle-parity-census.md) s4) stands unchanged (Mod 1, Mod 2, EQ and delay null at -314 dB or better against the firmware model; compressor and reverb the open ones); this census cannot say more because no FX slot runs inside the LLE host without the stand-ins.

## 5. What could not be run, and why

| Item | Reason |
|---|---|
| Synth, piano-only and most sample programs | the LLE is silent for them today (section 4); nothing to compare |
| Piano with the SMP bus tap for every piano program | each needs its own `.npno` (148 MB each, 155 programs) and the tap stand-in; the lane census already has Astoria Grand (+7.4 dB lane) |
| Sample programs with their own sample | the ARM has no storage model; one stand-in sample serves every layer |
| FX off programs | 4 of 384 programs, none sounds at the LLE |
| OS v1.68 | not downloaded: the bank is v1.66 and the images must match it (v1.68 needs its own address table, [AGENTS.md](../../AGENTS.md)) |
| Hardware | no recording of the factory programs exists here; every number is core versus LLE, not versus the instrument |
| Repeats | one deterministic run per program, one note, one velocity |

## Implications

- The census gives a complete per-program organ table (33 programs) and shows the organ gap is a family property: the LLE lane has no high band, so the ranking mostly orders how much high-band content (percussion, key click) the native program has. It does not justify an organ default change (D22 needs a hardware clip).
- Synth is 161 of 384 programs and has no LLE number; the first lane to bring up (ns4-y6wg) changes the table most. Re-run `tools/lle_program_census.py` after it lands: the same CSV gains rows.
- The `route` stand-ins fix the organ decay and give a host to the 27 organ programs that sound under them (11 stay silent), so ns4-xic0 (FX install) is the cheapest way to turn the 18 silent-host organ programs into host-compared rows.

## Follow-ups

1. Re-run after the synth lane (ns4-y6wg), the FX install (ns4-xic0) and the sample layers B and C (ns4-jejc): `uv run python tools/lle_program_census.py run ... ` then `collect`.
2. A per-program piano run once the SMP bus tap is not a stand-in (ns4-d83b).
3. Replace the crude decay column with the envelope fit of [program-ranking](program-ranking.md) if a decay gap becomes the question.

## Reproduce

```bash
cargo build --release -p nord-tools --bin lle_golden -p nord-core --bin ns4
# images: see Sources (golden image directory, never committed), then
uv run python tools/lle_program_census.py run --work W --images target/lle_img \
  --backup ".reference/bank/Nord Stage 4 Factory Restore RevK v1.66.ns4b" --bin target/release \
  --sample SAMPLE.nsmp4 --csv docs/research/data/program-ranking.csv --jobs 4
uv run python tools/lle_program_census.py collect --work W \
  --csv docs/research/data/program-ranking.csv --out docs/research/data/lle-program-census.csv
```
