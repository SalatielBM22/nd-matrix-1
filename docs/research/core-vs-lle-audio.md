# Core versus LLE audio: the first measured comparison (B3 Old Forest)

- **Checked:** 2026-12-05 (sections 1 to 8: 2026-12-04)
- **Sources:** `tools/percussion_compare.py` (section 9), `tools/compare_core_lle.py` (new, `tools/tests/test_compare_core_lle.py`), `lle_golden --wav` (new, `crates/nord-lle/src/golden/cli.rs`), [golden-audio](golden-audio.md) s6 (why the streams were silent, PR 797), [lle4-live-audio](lle4-live-audio.md) s3 (per-bus levels), [audio-remaining](audio-remaining.md) rows 3 and 9, local OS v1.66 images (`C:/tmp/lledir5`: ARM, PNO, ORG, SY, SMP, FX, `arm/eeprom-organ.bin` = "B3 Old Forest" made by `tools/make_program_eeprom.py`, `arm/boot_log.jsonl`), factory bank `Nord Stage 4 Factory Restore RevK v1.66.ns4b` (entry `Program/Bank A/B3 Old Forest.ns4p`). No vendor bytes, programs or WAVs are committed (D20, D128); the WAVs are in `C:/tmp/core_vs_lle/`.
- **Question:** the native core (`ns4 render-patch`) and the LLE engine (real ARM + SHARC images) get the same program, note and velocity. How far apart are the two host buffers in level, onset, spectrum, envelope and tail, and what is the first hypothesis for each gap?

## 1. Case and why

| Choice | Value | Why |
|---|---|---|
| Program | "B3 Old Forest" (Bank A): organ layer A drawbars `[8,8,6,4,0,0,7,0,0]` (16', 5 1/3', 8', 4', 2 2/3', 2', 1 3/5', 1 1/3', 1'), soft percussion, vibrato C1, rotary off, Spring reverb 0.622 on, organ level 1.0 | The only program whose LLE output is audible today: the organ sounds on PNO core 1 and FX Core1 passes it ([golden-audio](golden-audio.md) s6). Piano needs the SMP chip and the sample library (FAT/NAND not modelled); SY and SMP stay silent (`sy-voice-trace`). |
| `pno-key` | note 60, velocity 100 (the golden's note script) | One note: harmonic table is readable. |
| `fx-chain` | notes 48, 60, 67 (C major triad), velocity 100 | Same program through the same chain with three tone-wheel groups at once. |
| Timing | LLE: on at tick 1,500, off at 7,500 of 12,000 ARM ticks (24,000 ticks = 1 s: on 0.0625 s, off 0.3125 s, 0.5 s total, 21,700 host frames at 43,402.34375 Hz). Core: on at frame 0, off at frame 12,000 (0.25 s), 24,000 frames at 48 kHz. Same held time (0.25 s). | The golden schedules the script at 1/8 and 5/8 of the run (`Scenario::events`); the core needs no pre-roll, so the tool cuts both to the onset. |
| Level | LLE: volume event 127 (`master_volume_message(127)`, FX master word 1.0; ASSUMED panel setting). Core: master left at its default (no `--master` flag exists in `render-patch`; the render path has no extra gain) | Equal by construction as far as the two interfaces allow; see the level gap below, which is the largest difference. |
| FX | LLE: the program's own FX through the firmware chain (FX1 = host, FX2 silent). Core: `--firmware-all --firmware-routing` (and the default flags for comparison) | The core row "all" is the closest to firmware; "def" is the product default. |

## 2. Commands (all local; WAVs are never committed)

```bash
export NS4_LLE_DIR=C:/tmp/lledir5 CARGO_TARGET_DIR=C:/tmp/gold_target
# LLE host buffers (12,000 ticks, ~1 min each in release); also writes the digests to a scratch pin file
cargo run --release -p nord-tools --bin lle_golden -- --dir $NS4_LLE_DIR --scenario pno-key \
  --scenario fx-chain --ticks 12000 --pins C:/tmp/core_vs_lle/pins.txt --write --wav C:/tmp/core_vs_lle
# native core, same program and notes (entry names: ns4 backup <ns4b> --list)
NS=C:/tmp/gold_target/release/ns4.exe
BK=".reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b"
E="Program/Bank A/B3 Old Forest.ns4p"
$NS render-patch "$E" --backup "$BK" --note 60 --velocity 100 --frames 24000 --hold 12000 \
  --firmware-all --firmware-routing --wav C:/tmp/core_vs_lle/pno-key_core_all.wav
$NS render-patch "$E" --backup "$BK" --notes 48,60,67 --velocity 100 --frames 24000 --hold 12000 \
  --firmware-all --firmware-routing --wav C:/tmp/core_vs_lle/fx-chain_core_all.wav
# comparison (the harmonic table needs --f0: 130.8128 = the 16' footage of note 60)
python tools/compare_core_lle.py C:/tmp/core_vs_lle/pno-key_core_all.wav C:/tmp/core_vs_lle/pno-key_12000.wav \
  --core-off 0.25 --lle-on 0.0625 --lle-off 0.3125 --f0 130.8128 --json C:/tmp/core_vs_lle/pno-key_all.json
python -m pytest tools/tests/test_compare_core_lle.py
```

The variants "def" (no firmware flags) and "ts_b3wheels" (`--firmware-all --firmware-routing --tone-source b3wheels`) use the same command with those flags. `lle_golden --wav DIR` writes `DIR/<scenario>_<ticks>.wav`, 32-bit float stereo, header rate 43,402 (exact rate 43,402.34375 Hz, `FIRMWARE_FRAME_RATE_HZ`); the tool resamples it band-limited (FFT) to 48 kHz. Method of the tool: onset = first 2 ms RMS frame within 30 dB of the peak frame; both files are cut to start 10 ms before their own onset; level, 5 band powers, third-octave shape with the gain removed, harmonic bins, 10 ms RMS envelope correlation, release levels, and a null test (best lag within 3 ms, least-squares gain). Every number below is `EMPIRICAL` (one run each; both renders are deterministic).

## 3. Result (2026-12-04, one run each)

Core row "all" (`--firmware-all --firmware-routing`); "def" in brackets where it differs by more than 1 dB. lle minus core, dB.

| Measure | `pno-key` (note 60) | `fx-chain` (48, 60, 67) |
|---|---|---|
| Peak dBFS, core / LLE | -8.5 / -36.4 (def -9.8) | -5.5 / -31.2 (def -5.0) |
| RMS dBFS, whole file, core / LLE | -19.7 / -44.4 | -17.1 / -41.5 |
| **Level gap, held part (0.26 s before key-off), RMS** | **-24.3** (def -23.6) | **-23.9** (def -23.1) |
| Level gap, peak | -27.8 | -25.6 |
| Key to first sound | LLE first host frame 2,714 = 62.5 ms = the key tick (core 0 ms): **no latency at 2 ms resolution** | same (2,714) |
| Band power gap sub / low / mid / high / air (whole window) | -21.5 / -24.7 / -28.1 / **-59.6** / -39.0 | -30.7 / -23.7 / -26.7 / **-54.9** / -38.5 |
| Spectral shape (gain removed, 19 third-octave bands, 100 Hz to 8 kHz) | mean abs 12.9 dB, tilt **-6.5 dB/oct** | 12.1 dB, **-6.2 dB/oct** |
| Envelope, 10 ms RMS dB, correlation | 0.92 (def 0.97) | 0.92 (def 0.97) |
| **Level of the 100 ms block after the key-off block, re the block before (core 0.3 to 0.4 s, LLE 0.4 to 0.5 s)** | core -11.1 (def -20.8), **LLE -111.2** | core -9.5 (def -19.8), **LLE -105.4** |
| Null test, residual re core after gain match | -3.2 dB (no waveform match) | -1.1 dB |

Peak per stage (`lle_golden`, same run): `pno1` 0.1004 (-20.0 dBFS), `fx1` = `host` 0.01514 (-36.4 dBFS), `fx2`, `pno2`, `org1`, `org2`, `sy`, `smp` exactly 0. The level gap splits into **-11.4 dB** peak (-7.9 dB held RMS) between the core host buffer and the PNO core 1 lane, and **-16.4 dB** through the FX chain.

**Lane against host (follow-up run, `--wav` now also writes `pno-key_12000_pno1.wav` and `_fx1.wav`):** `compare_core_lle.py pno1 fx1` gives a flat -16.4 dB in every band (sub to air), shape error 0.0 dB, tilt 0.0 dB/oct, waveform null -32.6 dB after the gain match, correlation 1.00, same onset. So FX1 acts here as a **pure gain of 0.151 with no filtering, no reverb and no tail**: the missing brightness and the missing tail are not made by the chain, they are in the lane (and the reverb is missing from the chain). Core host against the lane: peak -11.4, held RMS -7.9 dB; bands sub -5.1, low -8.3, mid -11.7, high -43.2, air -22.6 dB (whole window); tilt still -6.5 dB/oct.

Partials of note 60 (spectral peaks of the held part; the 16' footage is 130.81 Hz). **Both renders have lines at the same five frequencies** (131, 262, 393, 523, 1,308 Hz) and every other harmonic bin of 131 Hz in the LLE is at least 40 dB below the 16' line: the drawbar-to-wheel assignment and the tone wheel frequencies agree. The amplitudes do not:

| Partial | 16' (131 Hz) | 8' (262) | 5 1/3' (393) | 4' (523) | 1 3/5' (1,308) |
|---|---|---|---|---|---|
| Drawbar position | 8 | 6 | 8 | 4 | 7 |
| 3 dB per step re the 16' (nominal, not a firmware value) | 0 | -6 | 0 | -12 | -3 |
| Core "all", dB re 16' | 0 | -20.5 | -13.5 | -16.0 | -17.9 |
| LLE, dB re 16' | 0 | -9.6 | -2.9 | -22.8 | -17.3 |
| Core `b3wheels` (see below) | 0 | -21.1 | -18.1 | -20.9 | -16.6 |

(Core "all" absolute level of the 16' line: -17.3 dBFS; LLE -44.3 dBFS.)

Tone source of the core, `pno-key`, level gap (RMS held part) and shape: `all`/`firmware` -24.3 dB, shape 12.9; `def` -23.6, 13.4; `b3wheels` -14.8, 17.2 (tilt -8.6, so further from the LLE shape). `legacy` and `vox` give the same partial table as `def` (16' 0, 8' -18.2, 5 1/3' -14.5, 4' -15.7, 1 3/5' -9.3). None of the five tone sources reproduces the LLE profile (8' -9.6, 5 1/3' -2.9, 4' -22.8).

## 4. Differences and first hypotheses

| # | Difference | Size | First hypothesis | Check that would settle it |
|---|---|---|---|---|
| 1 | **Level**: LLE host is far quieter | -24 dB held RMS (lane -7.9, chain -16.4 flat) | Lane: the core's organ level `K = 2.8` (+8.9 dB over piano, EMPIRICAL OQ24, D106, D113; [audio-remaining](audio-remaining.md) row 3) and the lane scale of the PNO output are not the firmware's. Chain (measured, flat gain 0.151): FX Core1 input stage 0.1866 ([piano-receiver-scale](piano-receiver-scale.md)) plus the master fade-in and the ASSUMED volume 127; the real panel volume and the DAC stage after the host are not modelled in either engine. The two renders are therefore not on the same absolute scale yet | Core lane before FX (no `render-patch` flag gives it); measure the hardware level of the same program |
| 2 | **No release tail in the LLE**: -105 to -111 dB (digital silence) in the block after the key-off block; the core keeps -9.5 to -11 dB (Spring reverb 0.622, `all`) | tail absent | FX Core2 is silent in the engine ([lle4-live-audio](lle4-live-audio.md): stage chain is the null stub `0x1249D2`, output pointer `DM(0xC03D7)` reads 0); the reverb runs on FX Core2 or its output is lost | Open item of lle4-live-audio; an FX1-only reverb in the core (`--firmware-reverb` off) is not the same test |
| 3 | **Brightness** (see section 7: much of rows 1 and 3 is the program's own FX and vibrato in the core, absent in the LLE): LLE has almost nothing above 2 kHz (high band -55 to -60 dB, air -39 dB, tilt -6.2 to -6.5 dB/oct, partials above the 10th below -100 dB re the 16' line) | large; **in the lane**, FX1 is flat | Core adds key click, percussion edge, the vibrato/chorus (C1) sidebands and a non-linear drive; the LLE carries pure wheel lines only. Could also be a missing firmware stage (percussion, vibrato) in the LLE lane or a different wheel waveform (core wheels carry harmonics, [organ-weights](organ-weights.md)) | Run the LLE with the program's percussion and vibrato off and the core likewise; compare |
| 4 | **Partial balance** (table above) | up to 20 dB per line | The core's partial weights (`B3Wheels` or the default tone source) differ from the firmware's drawbar law, which in the LLE follows the nominal 3 dB per step only roughly (8' -9.6 against nominal -6; 4' -22.8 against -12 shows percussion or a footage dependent weight). Row 9 of audio-remaining ([organ-presence-rerun](organ-presence-rerun.md)) already prefers `B3Wheels` for Old Forest on presence against the video, and this measurement does not confirm it: `b3wheels` is farther from the LLE here | Done in section 7: the LLE follows a smooth law, the core scatters by up to 15 dB |
| 5 | Onset, envelope during the held part | none measurable: key-to-sound 0 ms on both (2 ms resolution), envelope correlation 0.92 to 0.97 | none needed | Finer onset: 0.2 ms frames |
| 6 | Waveform null | -1 to -3 dB (no match) | Expected: wheel phases are free-running in the core and unknown in the LLE; the null test only means something when the spectra agree first | Read rows 3 and 4 first |
| 7 | Chord (`fx-chain`) | same gaps as the single note (-23.9 dB held, high -55 dB); the 48/60/67 lines add one group | none new | Not repeated per line |

No difference above is a clear bug of the harness or the core on this evidence: the LLE host path is incomplete (FX2, row 2) and the two levels are not on the same absolute scale (row 1), so the first actions are measurements, not fixes. Defaults are untouched (D22, D136).

## 5. What the comparison cannot yet claim

- No claim that the core is closer to the hardware than the LLE or the reverse: the LLE is the reference only where its model is complete, and rows 1 to 3 are partly LLE gaps.
- One program, one velocity (the organ ignores it), one run length; no run of the real hardware.
- The 43,402 Hz header rounding is 8 ppm; the tool uses the exact rate.
- `fx2` silent also means the host holds FX1 alone (ASSUMED routing, [lle4-live-audio](lle4-live-audio.md) s4).

## 6. Next programs

| Program | Engine | Why |
|---|---|---|
| "B3 Chords n Solo" | organ | Has no effect enabled: the FX1 stage is the null stub and the host is silent (lle4-live-audio s3). Useful as the test that tells FX-gap from lane-gap once FX Core1 passes it, not before |
| One organ program per model (Vox, Farfisa, Pipe) with an effect on | organ | Same PNO core 1 path should work; each tests a different core model (the core has four organ engines, the LLE one lane). Needs the EEPROM made with `tools/make_program_eeprom.py`; not run here |
| A drawbar sweep (one bar 8, rest 0) | organ | Done, section 7 |
| First piano and synth | piano, synth | Blocked: piano needs the SMP chip and sample library through FAT/NAND; the synth and sample lanes wait on the `sy-voice-trace` finding. Add them to `SCENARIOS` when a voice starts |

## 7. Drawbar sweep (2026-12-04, follow-up)

- **Question:** with one drawbar at a time (that bar 8, the other eight 0, percussion off), which partial level law does each engine follow, and where does the core leave the firmware lane?
- **Programs:** `ns4 store-program oldforest.ns4p dbK.ns4p --drawbars <one 8> --percussion off` (new flags, `crates/nord-core/src/store_organ_edit.rs`, tests there); EEPROM per program with `tools/make_program_eeprom.py`; one directory per program (junctions to the images, own `arm/eeprom-organ.bin`). Everything else is the case of section 1 (note 60, velocity 100, 12,000 ticks, volume 127).
- **Commands:**

```bash
for k in 0 1 2 3 4 5 6 7 8; do   # bar k at 8: 16', 5 1/3', 8', 4', 2 2/3', 2', 1 3/5', 1 1/3', 1'
  d=$(python -c "print(','.join('8' if i==$k else '0' for i in range(9)))")
  $NS store-program oldforest.ns4p db$k.ns4p --drawbars $d --percussion off
  python tools/make_program_eeprom.py C:/tmp/lledir5/arm/eeprom.bin db$k.ns4p sweep/eeprom-db$k.bin
  $NS render-patch db$k.ns4p --note 60 --velocity 100 --frames 24000 --hold 12000      --firmware-all --firmware-routing --wav sweep/core$k.wav
done
# lle_golden --dir <dir with that EEPROM as arm/eeprom-organ.bin> --scenario pno-key --ticks 12000 --wav sweep/wav$k
python tools/drawbar_sweep_compare.py C:/tmp/core_vs_lle/sweep
```

Level of the bar's own line (strongest bin within 3 % of its frequency, held part from onset + 60 ms, 200 ms long; Hann scalloping up to 1.4 dB). The LLE lane is `pno1` (before FX); the host is the lane minus 16.4 dB for every bar (`lle host` column of the tool, same differences):

| Bar | Core `all` dBFS | re 16' | Core `b3wheels` dBFS | re 16' | LLE lane dBFS | re 16' |
|---|---|---|---|---|---|---|
| 16' | -14.2 | 0 | -23.4 | 0 | -24.0 | 0 |
| 5 1/3' | -30.5 | -16.3 | -42.5 | -19.1 | -27.4 | -3.4 |
| 8' | -24.8 | -10.6 | -36.7 | -13.3 | -27.6 | -3.6 |
| 4' | -29.2 | -15.0 | -42.1 | -18.7 | -29.4 | -5.4 |
| 2 2/3' | -35.6 | -21.4 | -50.4 | -26.9 | -30.7 | -6.7 |
| 2' | -26.6 | -12.4 | -43.3 | -19.8 | -31.6 | -7.6 |
| 1 3/5' | -28.6 | -14.4 | -37.6 | -14.2 | -38.8 | -14.8 |
| 1 1/3' | -25.1 | -10.9 | -39.5 | -16.1 | -34.6 | -10.6 |
| 1' | -18.2 | -4.0 | -40.2 | -16.8 | -37.7 | -13.7 |

Mean absolute gap to the LLE lane over the eight other bars (dB re 16'): core `all` 7.4, core default 7.6, core `b3wheels` 10.0.

Reading:

- **The LLE follows one smooth law**: -3.4, -3.6, -5.4, -6.7, -7.6 dB for the five lowest bars, then -14.8 (1 3/5'), -10.6 (1 1/3'), -13.7 (1'): a monotone fall with footage plus the high wheels' taper, as the ARM weight tables give (`organ-weights.md`, `arm_organ_weights.py`). Every bar is a clean single line of its own pitch.
- **The core, with the program's FX and vibrato on, does not** (superseded below: the scatter is those effects, not the tone source): its bars scatter between -4 and -21 dB re the 16' (5 1/3' is 13 dB below the LLE's, 2 2/3' 15 dB, the 1' 10 dB above). The core `all` 16' line is 9.8 dB above the LLE's (-14.2 against -24.0); with `b3wheels` it is 0.6 dB from it (-23.4), so the lane level of the 16' bar agrees with `b3wheels` while the other bars do not. The 9.8 dB is close to the organ-versus-piano level `K = 2.8` (+8.9 dB, EMPIRICAL OQ24, D106, D113): hypothesis only, one bar.
- First reading of the table (superseded by the bullets below): the 16' bar looked overweighted. It is the program's amp and SpinBass that favour it.
- **The drawbar level scale is not the cause (checked 2026-12-04).** The core already carries the verified curve `0, 3, 6, 13, 22, 39, 62, 87, 127` (`FIRMWARE_DRAWBAR_CURVE`, `organ/drawbar.rs`, tests `firmware_curve_values_and_clamp` and `firmware_curve_db_levels`), and in this sweep every bar sits at position 8, so the scale gives all bars the same weight in both engines.
- **The ARM sends the core the same weights.** The LLE key-down burst of bars 16', 5 1/3' and 4' (`lle_golden --wav` now also writes `<scenario>_<ticks>_<chip>_posts.txt`) writes `W = 0.031733`, `0.036577`, `0.032217` and `A = 0.3755`, `0.3425` for note 60: exactly `b3_keys::KEY_W` row 60 and `WHEEL_GAIN`. So weights and wheel gains are not the cause either.
- **The cause is the rest of the core chain, not the tone source.** The B3 layer alone (`organ/b3_bar_tests.rs`, scanner off, no FX) gives the bars re the 16' as `0, -2.8, -3.1, -4.9, -6.1, -7.6` dB against the LLE lane `0, -3.4, -3.6, -5.4, -6.7, -7.6` (within 0.6 dB; test `without_the_scanner_the_b3_bars_follow_the_lle_lane_within_one_db`). With the C1 scanner on, the same bars fall by up to 6 dB more (test `the_c1_scanner_moves_the_bars_by_several_db_and_the_lle_lane_has_none`). The full engine adds the program's own effects: Old Forest has the amp model (type 50, drive 1.42), Mod2 `SpinBass`, Spring reverb and vibrato C1 on. Rendering the same program with the new `store-program` edits `--vibrato off --organ-fx off --percussion off` and one bar at a time:

| Bar | Core `b3wheels`, FX/vibrato off | LLE lane | Core default source, FX/vibrato off |
|---|---|---|---|
| 5 1/3' | -3.4 | -3.4 | -0.9 |
| 8' | -3.6 | -3.6 | -0.6 |
| 4' | -5.4 | -5.4 | -0.6 |
| 2 2/3' | -6.3 | -6.7 | -0.2 |
| 2' | -8.0 | -7.6 | -0.4 |
| 1 3/5' | -9.1 | -14.8 | -0.5 |
| 1 1/3' | -9.0 | -10.6 | -1.1 |
| 1' | -13.0 | -13.7 | -1.3 |

- **Reading.** (1) `b3wheels` reproduces the firmware lane for the five lowest bars to 0.4 dB and for the 1' to 0.7 dB; 1 3/5' (5.7 dB too loud) and 1 1/3' (1.6 dB) are the bars whose footage weight the core takes from the 4' column (ASSUMED, `b3_keys::footage_column`). (2) The default tone source of the B3 model is the flat one (every bar within 1.3 dB): it does not follow the firmware lane at all; `b3wheels` does. This contradicts the earlier ear based preference for the default in row 9 only in what it measures (the lane, no FX): the audio parity question stays with the owner (D22, D136). (3) The "scatter" of the first sweep (up to 15 dB) came from the program's amp, SpinBass, reverb and vibrato in the core, which the LLE does not run: **the LLE FX1 is a flat 0.151 gain (section 3), so the program's amp, Mod2 and reverb are absent from the LLE host.** (4) 16' absolute level, `b3wheels` -30.5 dBFS, default -22.1, LLE lane -24.0: the lane is 2.1 dB under the default source and 6.5 dB over `b3wheels`.
- **Whole program with the same edits** (`store-program --vibrato off --organ-fx off`, percussion as stored, note 60, core `--firmware-all --firmware-routing`, against the lane `pno1`): default source held RMS -5.2 dB, envelope correlation 0.99, band gaps sub 0 / low -3.2 / mid -16.1 / high -33.6 / air -36.6 dB, tilt -6.0 dB/oct; `b3wheels` held RMS +5.2 dB, corr 0.98, sub +6.9 / low +6.5 / mid -1.8 / high -28.1. The level is now within about 5 dB (it was 24 dB against the host), and the remaining gap is the high band (the LLE lane has no energy above about 2 kHz; the core adds percussion and key click harmonics, to be checked with percussion off).

Not claimed: one note (60), velocity 100, percussion and vibrato scanner off/on as in the program (vibrato C1 stays on in both), one run each; bars are measured one at a time, so interaction (key foldback, wheel crosstalk) is not covered.

## 8. Footage weights above the 4' (2026-12-04, follow-up)

`lle_golden --notes 36,48,60,72,84` (new flag, replaces the note script of the scenario) over the nine drawbar programs of section 7, key-down `W` at `DM 0x951F1 + (wheel - 36)`, pass 1360, wheel = key + footage offset:

| Footage | W key 60 | W key 72 | W key 84 | re 4' column (60 / 72 / 84) | Used |
|---|---|---|---|---|---|
| 4' (reference) | 0.03222 | 0.03197 | 0.02398 | 1 | 1 |
| 2 2/3' | 0.03052 | 0.03294 | 0.02301 | 0.95 / 1.03 / 0.96 | 0.979 |
| 2' | 0.03197 | 0.03149 | 0.02011 | 0.99 / 0.98 / 0.84 | 0.939 |
| 1 3/5' | 0.01647 | 0.01575 | 0.01211 | 0.51 / 0.49 / 0.51 | 0.503 |
| 1 1/3' | 0.02640 | 0.02471 | wheel 115, no write | 0.82 / 0.77 | 0.796 |
| 1' | 0.02955 | 0.02640 | wheel 120, no write | 0.92 / 0.83 | 0.872 |

The 1 3/5' weight is half the 4' weight (-6 dB) at all three keys: that is the 5.7 dB of section 7. The first four footages match `KEY_W` at key 60 (0.03173, 0.03658, 0.03294, 0.03222). Keys 36 and 48 wrote only 1e-5..5e-5 at pass 1384 (no usable weight; unexplained, likely a lower zone or a late partial write).

Core: `b3_keys::upper_footage_ratio` multiplies the 4' column for footages 4..8 (EMPIRICAL, three keys, spread up to 0.16 for 2' at key 84). Test `without_the_scanner_the_b3_bars_follow_the_lle_lane_within_one_db` now covers all nine bars (failed first: bar 6 core -8.2 dB, LLE -14.8 dB) and passes within 1 dB. Default render hash is unaffected (the `B3Wheels` source is opt-in, D22).

## 9. Lane per program and percussion on versus off (2026-12-05, follow-up)

- **Question:** with the route of PR 843/847 in place, how do the PNO core 1 lane of the LLE and the native core compare per program (B3 Old Forest, Vintage Vox J3), and what does the percussion switch do on each engine?
- **Why the lane:** it is independent of the FX gap (the chain stages are still inert, [lle-strip-tx](lle-strip-tx.md)); the core is rendered with `--vibrato off --organ-fx off` so no amp, Mod2, reverb or vibrato scanner is on its side either. Note 60, velocity 100, volume 127 (ASSUMED), 12,000 ticks.
- **Programs:** `store-program` copies of the factory entries: `b3_on` / `b3_off` (Old Forest, `--percussion on|off`), `voxj3` (`ns4 backup <ns4b> --extract "Program/Bank A/Vintage Vox J3.ns4p"`), each with `_lane` copies (`--vibrato off --organ-fx off`) for the core.
- **Commands:**

```bash
NS4_LLE_CORE_ALIAS=pno1:pno2 NS4_LLE_STRIP_TX=pno2:c0000:fx1:2 lle_golden --dir <dir_X>   --scenario pno-key --ticks 12000 --pins <scratch> --write --wav <wav_X>      # lane = pno-key_12000_pno1.wav
ns4 render-patch X_lane.ns4p --note 60 --velocity 100 --frames 24000 --hold 12000   --firmware-all --firmware-routing [--tone-source b3wheels|vox] --wav core_X.wav
python tools/compare_core_lle.py core_X.wav <wav_X>/pno-key_12000_pno1.wav --core-off 0.25   --lle-on 0.0625 --lle-off 0.3125 --f0 130.8128
python tools/percussion_compare.py --core core_on.wav core_off.wav --lle lle_on.wav lle_off.wav --f0 130.8128
```

A golden directory needs `boot_log.jsonl` next to `arm/` (copy it from the base directory): without it the B3 programs run silent on every chip (found the hard way, no error is printed).

### Lane level and spectrum (LLE lane minus core, dB; held part, 0.26 s before key-off)

| Program, core tone source | Held RMS | Shape (gain removed) | Lines (16', 8', 5 1/3') | Reading |
|---|---|---|---|---|
| B3 (percussion on), default `all` | -5.2 | mean abs 10.3 dB, tilt -6.0 dB/oct | -1.9, -4.9, -4.5 | mid -18 dB, high -36 dB: the default source has much more upper energy than the lane (harmonics 4 to 10 are 11 to 41 dB higher in the core) |
| B3 (percussion on), `b3wheels` | +5.4 | mean abs 14.0 dB, tilt -7.6 dB/oct | +6.5, +6.7, +6.5 | a constant +6.5 dB on every drawbar line (16', 8', 5 1/3', 1 3/5' at +6.4); high band -10.9 dB and air -24 dB in the lane |
| B3 (percussion off), `b3wheels` | +5.8 | mean abs 14.8 dB, tilt -7.8 dB/oct | +6.5, +6.7, +6.5 | the 4' line is +5.9 as well: the offset is one gain |
| Vox J3, default `all` | -15.8 | mean abs 4.7 dB | -12.4, -17.5, -20.5 | lane 16 dB under the default source |
| Vox J3, `vox` | +6.2 | **mean abs 0.8 dB, tilt 0.0** | +6.4, +6.6, +6.6 | every band and every line +6.2 to +6.9 dB; null residual -10.5 dB re core |

Reading: (1) the opt-in sources `b3wheels` and `vox` have the lane's line structure; what is left is one constant gain, +6.5 dB (B3) and +6.2 dB (Vox), the same sign and size on both. The cause is not found (the LLE volume event 127 is ASSUMED, `b3wheels` is 6.5 dB under the lane in section 7 as well). (2) The default `all` source of the core is the farthest from the lane in shape on B3 (bright) and in level on Vox. Neither is evidence for a default change (D22, D136). (3) The B3 high band of the lane is 11 to 28 dB under `b3wheels` (2 to 8 kHz): not explained (key click and scanner are off in the render, the lane has no tail of the high wheels).

### Percussion on minus off (dB, lane and core, bands and the 8', 4', 2 2/3', 2' lines)

| Engine | Window after onset | h2 (8') | h4 (4') | h6 (2 2/3') | h8 (2') | mid band |
|---|---|---|---|---|---|---|
| core `all` | 0 to 60 ms | 0.0 | **+13.6** | 0.0 | +13.1 | +2.5 |
| | 140 to 220 ms | 0.0 | +11.8 | 0.0 | +11.3 | +1.9 |
| core `b3wheels` | 0 to 60 ms | 0.0 | **+14.1** | 0.0 | +8.7 | +2.6 |
| | 140 to 220 ms | 0.0 | +12.2 | 0.0 | +12.2 | +2.2 |
| LLE lane | 0 to 60 ms | 0.0 | **-2.0** | 0.0 | -0.3 | -0.1 |
| | 140 to 220 ms | 0.0 | -2.0 | 0.0 | -2.0 | -0.1 |

EMPIRICAL (one run each, deterministic; `tools/percussion_compare.py`, windows of 60, 80 and 80 ms after the onset). **The LLE lane adds no percussion partial**: the 4' and 2' lines go down by 2.0 dB, which is the 0.794 step (-2.0 dB) of the drawbar words of the wheels shared with the percussion item ([organ-percussion-path](organ-percussion-path.md): `0x3EBDA560` to `0x3E96C750`, VERIFIED on the ARM). The DSP stage of this lane does not sound the percussion block, in line with the B3 processor `0x121E2B` ignoring it (PR 846). The core does the opposite: it adds +12 to +14 dB at the 4' and 2' lines, decaying by only 2 dB in 200 ms, and never applies the -2.0 dB step to the shared lines. So the percussion level of the core (gains `0.12 / 0.06`, `tau` 0.18 / 0.55 s) has no lane reference; it stays ASSUMED, and the -2.0 dB step is a VERIFIED firmware effect the core lacks (not changed here, D22).

Not claimed: one note and velocity; the hardware may add the percussion in a stage after this lane (the host is still FX-less); the constant +6.2 / +6.5 dB gain is not explained; the Vox lane is compared on the `vox` source only at note 60.

## Implications

- The comparison is repeatable: one command per engine and one for the tool. The first numbers say the engines are far apart in level (-24 dB), tail (none in the LLE) and brightness, and agree in which partials sound and when.
- Neither result is evidence yet for flipping a core default (D22, D136).
- Lane level: with the footage weights of section 8, the opt-in `B3Wheels` source follows the LLE lane within 1 dB for all nine bars of note 60 (one bar at a time, scanner off). That is a statement about the organ lane before FX, one key, one velocity; it does not say the default source is worse by ear (D22).
- Host level: the LLE host buffer is the lane times a flat 0.151 because the firmware never installs the FX stages in the engine run (PR 808, PR 813). Host-level numbers of the first comparison therefore measure the lane, not the program's amp, Mod2 or reverb, and the core-versus-LLE tail and brightness gaps in section 3 are largely a FX-presence difference, not a model error.

## Follow-ups

- [x] Write the chip streams (`pno1`, `fx1`) as WAVs from `lle_golden --wav` to split lane and chain level (row 1): done, FX1 is a flat -16.4 dB, the lane carries the brightness gap.
- [ ] Solve FX Core2 in the LLE (row 2) before using the tail as a reference. Diagnosed 2026-12-04 ([lle-fx-stage-install](lle-fx-stage-install.md)): the ARM never writes a stage record (0 of 2,765 posts to Core2, 1 of 3,506 to Core1, the master volume), its install pump is idle and the event that starts it is not sent by recall, a program change or a key; not fixed.
- [x] Drawbar sweep on both engines (section 7). [ ] Percussion and vibrato-off runs; a sweep at another note (foldback).
- [x] Core `DRAWBAR_7BIT` check: the scale is already in the core and tested; not the cause (section 7).
- [x] Localised the bar gap: weights match, the cause was the program's FX and vibrato in the core (section 7).
- [ ] Run the program's amp, Mod2 and reverb in the LLE (FX stage chain is null-stubbed: no ARM stage install is triggered, [lle-fx-stage-install](lle-fx-stage-install.md)) before comparing host buffers; until then compare the lane (`pno1`) with the core rendered with `--vibrato off --organ-fx off`.
- [x] Footage weights for 2 2/3' and up: captured per footage at notes 60, 72, 84, applied as `upper_footage_ratio` (section 8). [ ] Keys below 60 gave no usable weight; the ratio is a mean of three keys, not a table.
- [x] Percussion on versus off on both engines (section 9): the lane adds no partial, only the -2.0 dB step of the shared drawbar words; the core adds +12 to +14 dB and lacks the step.
- [ ] Explain the constant +6.2 dB (Vox) / +6.5 dB (B3) gain of the lane over the opt-in core sources, and the lane's 11 to 28 dB lower high band on B3 (section 9).
- [ ] Percussion in the lane needs a stage that sounds the block (not the B3 processor `0x121E2B`); until then the core's percussion level has no reference except hardware.
- [ ] Add organ programs per model; add piano and synth when the LLE voices them.
- [ ] Finer onset resolution; hardware level of the same program.
