# Master stage: the firmware output is a hard clip, not a limiter

- **Checked:** 2026-12-19 (`main` after PR #950; cloud session; OS v1.68 downloaded to `.reference/`, container `0x79C330`, fnv1a64 `61eb4b85d225b702`, unpacked and the five DSP images exported; no factory bank run, no hardware clips)
- **Sources:** [piano-receiver-scale](piano-receiver-scale.md) s1 (FX image listing `0x12284C..0x1228AC` master stage and `0x121321..0x121343` DAC word, VERIFIED by `tools/fx_input_path.py dac`), [firmware-parity-audit](firmware-parity-audit.md) s6 and `data/firmware-parity-audit.json` (`health`), [firmware-flag-audit](firmware-flag-audit.md) s5 and follow-up 7, `crates/nord-core/src/fx/master.rs`, `crates/nord-core/src/engine/mix.rs`.
- **Question:** The native output clamps at exactly 1.0 and 86 programs reach it under a dense chord (bean ns4-f9dk, OQ59). Does the firmware output stage limit or saturate, so that the native clamp should be a different curve?

## 1. What the firmware does at the output (already decoded)

| Stage | Behaviour | Status |
|---|---|---|
| FX input (SPORT3B copy) | NaN / Inf become 0, no multiply | VERIFIED (listing, run) |
| Master IIR | unity at DC | VERIFIED (run) |
| Master stage `0x12284C..0x1228AC` | `g = smooth(DM(0xB6518)) * DM(0xB6519) * DM(0xB651A)`; output word is the negated master-buffer sum times `g`, **clipped at `4 g`** (hard) | VERIFIED (listing, image words) |
| DAC word `0x121321..0x121343` | `word = fix(clip(2 x, 0.999)) * 2^31`, clip constant `0x3F7FBE77`; 0.5 and above all give `0x7FDF3B80` | VERIFIED (run, `fx_input_path.py dac`) |

Both firmware stages are **hard clips** (min / max against a constant). No stage in the decoded path has a knee, a gain-reduction state, a look-ahead or a tanh-like word. With `g = 0.1866` the master clip sits at `4 g = 0.7464`, above the DAC clip at float 0.4995 (DAC fraction 0.999), so the DAC clip is the one that acts.

## 2. What the native engine does

| Place | Behaviour |
|---|---|
| `fx/master.rs:92` `clamp_and_reconstruct` | Main pair after the master compressor: `clamp(-1.0, 1.0)`, counted in `clamped_frames`, then the 0.985 reconstruction one-pole |
| `engine/mix.rs:157` | Main pair is multiplied by the output trim **after** the clamp (trim range plus or minus 12 dB, 0 dB is exactly 1.0) |
| `engine/mix.rs:159` | Sub outputs 3 and 4 (`acc[2]`, `acc[3]`) skip the master bus; **they had no clamp before this PR**, now `MasterBus::hard_clip` (s6) |

Shape: hard clip, same as the firmware. Constant: 1.0 against 0.999 (0.009 dB) **if** the engine unit is the DAC fraction; that map is ASSUMED (OQ20, OQ24), so the level of the clip is not verified, only its shape. The shape question of OQ59 is answered: the engine model is the firmware's, and a limiter or soft clip would be an invention.

## 3. What the audit measured (versioned data, not re-run)

[firmware-parity-audit.json](data/firmware-parity-audit.json) `health`, 384 programs, no NaN, no Inf, no panic, no silent program:

| Test | Programs at full scale | Detail |
|---|---|---|
| 4 notes 48 55 64 72, velocity 100 | 9 (at most 30 samples each) | organ+piano 1, organ+synth 1, piano 4, piano+synth 3 |
| 11 notes 36..84, velocity 127 | 86 | organ 2, organ+piano 1, organ+piano+synth 5, organ+synth 2, piano 31, piano+synth 34, synth 11 |
| worst of the 11-note test | B3 Shade 25,134 of 262,144 samples (9.6 %), Synth Clarinet 4,322, Digi Heaven 1,502, Wooden Queen 1,282 | |

The full per-program list is in `health.stress_11_notes_v127` of the JSON (only the worst few are stored). Reproduce locally: `fw_parity_sweep` of [firmware-parity-audit](firmware-parity-audit.md) s1 (`cargo run --release -p nord-tools --bin fw_parity_sweep`, with its `--help` for the chord options).

## 4. Verdict

| Claim | Evidence | Verdict |
|---|---|---|
| The firmware output has a hard clip at DAC full scale | listing and run, s1, s6 | proven |
| The firmware has a limiter or soft clip between the bus sum and the DAC | s6: the output words are written only by the sum, the master stage and the DAC loop | none in the FX image (v1.68) |
| The native clamp shape is wrong | the shape matches | no |
| The hot staging (86 programs at 1.0) is a master-stage problem | the engine unit to DAC fraction map is ASSUMED 1:1; the hardware clips peak at -2.9 to -11.6 dBFS at unknown recording gain and velocity | not separable: it is the level question of OQ20 and OQ24, which D331 and D334 left at the default |
| Sub outputs sit inside the firmware clip | s6: the master stage and the DAC loop cover all 8 words (4 stereo pairs) | yes in the firmware; the engine now clamps them too |
| The output trim sits before or after the clip | the trim is not in these stages; its place is unknown | open, the engine keeps trim after the clip (ASSUMED) |

## 5. What cannot be proven without local data

| Missing measurement | Why it matters | Local command |
|---|---|---|
| Hardware clip of a dense chord at a known velocity | only this separates staging from a missing stage | one recording of a held 4-note chord (48 55 64 72, velocity 100) on a program that reaches 1.0 here (B3 Shade, Patch Fields), levels read against a known-gain input |
| 384-program sweep with the bank (no new peak, no new silence) | D22 guard | `cargo run --release -p nord-tools --bin fw_parity_sweep` and `tools/synth_validate.py`; the bank download (3.14 GB) was started, not used |
| Where the output trim sits relative to the clip | decides trim above 0 dB on Main | ARM trace of the trim sender (not found) |
| Gain-reduction word in the PNO, ORG, SMP and SY images | closes "no limiter" for the lanes | s6 covers the output path only; lane code was only counted (`CLIP` per image, no match to the output words) |

## 6. Local run on the v1.68 images (2026-12-19)

Commands: `python tools/ns4_dsp_images.py target/fw_unpacked/bank0_CODE.bin --out target/m68/dsp`, `ns4_dsp_ldr.py` / `ns4_dsp_raw.py` into `target/m68/img/<image>/`, `sharc-disasm <core1_sram.bin> 0 0x400000`.

| Check | Result |
|---|---|
| `python tools/fx_input_path.py target/m68/img/FX/core1_sram.bin dac --level 0.5` and `--level 4.0` | both `0x7FDF3B80` = 0.999000 of 2^31 (VERIFIED, v1.68; `0.25` gives `0x40000000`) |
| Master stage listing `0x2450AA..0x245140` (pc `0x12284C`) | `F9 = g`, `F10 = 4 g`; eight output words `0xC04D8, DA, DC, DE, E0, E2, E4, E6` each `* g`, then `CLIP BY F10`: all four stereo pairs |
| DAC loop `0x242648` (pc `0x121324`) | `LCNTR = 4`, each pass `F0 = F0 + F0`, `CLIP BY 0.999` (`0x3F7FBE77`), `FIX`: four stereo pairs |
| Writers of `0xC04D8..0xC04E6` | only the bus sum (`0x244FC0..0x245060`: minus three buffers `0xC2882`, `0xC2872`, `0xC04C0` and the matching E-side set), the master stage and the DAC loop. No envelope, no log or exp gain computer between them |
| `LOGB` / `SCALB` in the FX image | one `LOGB` at `0x240CC0` (pc `0x120660`), inside the peak-follower of the FX compressor row (`MAX(ABS ...)` chain), the ported Master Compressor, not a stage after the bus sum |
| `CLIP` counts per image (core 1) | FX 97, PNO 126, SMP 3, SY 62 (core 2: FX 88, PNO 408, ORG 408); FX clusters sit in the effect kernels `0x1207xx..0x1250xx`, 8 in the master stage; SMP clips are voice-local (`0x2502FC`, `0x380D96`, `0x38DA74`) and not near the output words |

## 7. Code change (default render unchanged)

`MasterBus::hard_clip` (`fx/master.rs`) is applied to Sub outputs 3-4 in `engine/mix.rs`. The default route is Main 1-2, so the default render and `render_hash` do not move; the change is visible only with a Sub route. Test `engine::mix::tests::sub_outputs_hard_clip_at_full_scale_like_the_main_pair` fails without the change (peak 189.7) and passes with it.

## Implications

- No limiter, no soft clip, no change to the default render: nothing in the firmware supports one (D338).
- The clamp stays as the model of the DAC hard clip; the Sub pairs now share it. The counter `clamped_frames` keeps the Main over-range visible.
- The 86-program count is a statement about the engine unit (OQ20, OQ24), not about the clamp.

## Follow-ups

1. Hardware chord clip at known velocity to separate staging from a missing stage.
2. Find the sender of the output trim to place it against the clip.
3. Scan the PNO, ORG and SMP lane code for a gain-reduction stage (s6 covers the output path only).
