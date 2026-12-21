# OQ20: the +13 dB between the SMP gain words and the DAC, against the LLE run of the real chain

- **Checked:** 2026-12-20
- **Data behind the tables (committed, derived numbers only):** `piano_oq20_held_rms` in [organ-hf-gap-and-oq20.json](data/organ-hf-gap-and-oq20.json). Local-only inputs: the factory backup and the `lle_golden` and native WAVs.
- **Sources (local, never committed):** the census work dir of PR 975 (`lle_golden --scenario smp-key`, `Astoria Grand`, 6,000 ticks, `PianoBindAtArm`, SMP bus tap stand-in; WAVs of the SMP lane and the host), `ns4 render-patch` of the same program (note 60, velocity 100, 24,000 frames, hold 12,000) at the product default, `--firmware-piano-chain`, `--piano-slew-fw` and both, `tools/compare_core_lle.py`; read: [piano-level-decomposition](piano-level-decomposition.md) (D331), [piano-bus-scale-end-to-end](piano-bus-scale-end-to-end.md) (D280), [piano-receiver-scale](piano-receiver-scale.md), [master-stage-clamp](master-stage-clamp.md), [smp-slew](smp-slew.md). Numbers only; no firmware byte, sample or audio is committed.
- **Question:** is there a stage of about 13 dB between the SMP gain words and the DAC in the SHARC / ARM images, where is it, and does the native default already absorb it at the D331 levels?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. Short answer

| Item | Result | Tag |
|---|---|---|
| Is there a stage in the code that runs? | **No stage was found in the executed code, and the LLE run does not show a 13 dB gain; this holds for the path up to the SMP bus tap, not yet for the firmware post-stage output (M3).** The LLE runs the unmodified ARM, SMP and FX images from the key press to the host buffer. The host path in this run uses the SMP bus tap stand-in (bus words scaled by `2^-29` instead of the firmware post-stage ring, `crates/nord-lle/src/golden/fw.rs`), so it does not yet show that the firmware post-stage output is present; the conclusion is qualified until M3 runs without the stand-in. Its piano host level at velocity 100 is **10.8 dB under the native default** and 8.3 dB **over** `--piano-slew-fw` (SMP lane: 7.4 under, 11.7 over). The decoded stages after the tap (FX output `2 x 0.1866`, DAC `clip(2 x, 0.999)`) are in that run and attenuate; the SMP post stage `2^-29` is replaced there by the tap stand-in, so its presence is not shown | VERIFIED (run, s2) |
| Where the 13 dB lives | it is a **difference of references**, not a stage: the clips put the native default within -3.4 to +0.2 dB of the hardware at transcribed velocities (D331); the same default is 10.8 dB over the firmware chain at velocity 100. The two facts agree if the hardware plays about 10 dB louder than the LLE chain at the same key, which needs a recording gain, a velocity scale or a stage that the LLE harness does not run | VERIFIED (numbers), the cause open |
| `--piano-slew-fw` against the LLE | the opt-in slew path (hold gain `0.21875 x level`, VERIFIED bit exact on the oracle) is 11.7 dB under the LLE SMP lane at the same note. So the part of the "missing 13 dB" that was blamed on the hardware is, for 8 to 12 dB, a gap between the native slew model and the firmware run, not between firmware and clip | VERIFIED (run), cause open (stroke level, tap, pace) |
| Does the native default absorb it | yes by calibration: the default (engine unit `level` at gain 1) sits at the clips (D331) without a firmware stage behind it; the level slope against velocity matches (0.127 / 0.128 dB per unit in D331, measured on multi-note clips at transcribed velocities; a single held note has a steeper slope, about 0.24 dB per velocity step in both the LLE and the native models, [PR 992](https://github.com/ymatrix1/nd-matrix-1/pull/992) M2, so the two slopes are not comparable). The firmware arithmetic taken at face value is 8 to 13 dB under the clips | VERIFIED (D331) |
| Default change | none (D22): the chain fails the guard, the slew path is 12.5 to 15.9 dB under the five clips D331 ran it on (not run on Grand Pad) | VERIFIED (D331 guard) |

## 2. Measurement

`tools/compare_core_lle.py NATIVE.wav LLE.wav --core-off 0.125 --lle-on 0.03125 --lle-off 0.15625 --f0 261.6256`, held window, the tool takes the mono mix of the two channels (`to_mono`); the L / R RMS of each file are near-equal (SMP lane -24.5 / -24.4 dB, native -19.1 / -19.9 dB, so the mono figures are the level of either channel to within 0.4 dB and the mix does not hide a one-sided lane). `diff` = LLE minus native.

| Native variant | native held RMS | diff vs LLE SMP lane (-25.3) | diff vs LLE host (-28.7) |
|---|---|---|---|
| default | -17.9 | **-7.4** | **-10.8** |
| `--firmware-piano-chain` | -15.3 | -10.1 | -13.4 |
| `--piano-slew-fw` | -37.0 | **+11.7** | **+8.3** |
| chain + slew | -34.4 | +9.0 | +5.6 |

(dB, `Astoria Grand`, note 60, velocity 100.) The LLE host is 3.4 dB under its own SMP lane here (the FX output stage); the census attributes the host gap of the organs to the missing program FX, which does not apply to this lane at the default piano rack.

Velocity is not ruled out: the transcribed values (median 43 to 65) are only ordinal ([piano-transcription](piano-transcription.md)), not absolute MIDI velocities, and the single-note slope is about 0.24 dB per velocity step (PR 992), so 10.8 dB is roughly 45 velocity steps at that slope; whether the clips were played that much harder than the transcription says stays open until M1 measures known velocities.

## 3. What decides it (the measurement that is missing)

The three candidates cannot be told apart without hardware at a known level, because every clip carries an unknown recording gain (D72) and the transcriber velocity scale is ordinal ([piano-transcription](piano-transcription.md)).

| # | Measurement | Command | Settles |
|---|---|---|---|
| M1 | Digital capture of the Nord Stage 4 USB audio out (24 bit, no analog stage, no normalisation), `Astoria Grand` (Bank A) or any program of [piano-level-clips](data/piano-level-clips.json) in factory state, master volume at the knob stop, one note C4 held 2 s at MIDI velocities 32, 64, 100, 127 (MIDI in, Touch Medium, velocity curve normal) | `ns4 render-patch "Program/Bank A/Astoria Grand.ns4p" --backup <ns4b> --note 60 --velocity V --frames 96000 --hold 96000 --wav NATIVE.wav` for the native side (the note stays held for the whole 2 s file), `tools/compare_core_lle.py NATIVE.wav CAPTURE32.wav --lle-rate <capture rate in Hz> --core-off 2.0 --lle-off 2.0` (the held RMS block is only printed when both key-off times are given) (the tool ignores the second WAV's header rate; it reads float32 and 16-bit PCM only, so convert a PCM24 capture losslessly first, e.g. `ffmpeg -i cap24.wav -c:a pcm_f32le CAPTURE32.wav`) for the held RMS offset | the absolute offset (recording gain removed) and the velocity law of the hardware: whether the default, the chain or the LLE level is the hardware level |
| M2 | LLE run of the same note at the four velocities (`lle_golden --scenario smp-key`, velocity in the script) | same as the census | whether the LLE velocity slope is the native one (done by PR 992: about 0.24 dB per unit for both, so no stroke-level term is missing in the slope) |
| M3 | LLE with the SMP post-stage gate words left to the ARM instead of the tap (ns4-d83b) | ARM settle job writes 0.0 at ticks 419 to 443 today | whether the tap stand-in or the pace (D283) costs level |

Until M1 exists the native default stays the calibrated level (D331) and `--firmware-piano-chain` / `--piano-slew-fw` stay opt-in.

## Implications

- OQ20's "+13 dB stage" is not found as a code stage: the LLE run (with the SMP bus tap stand-in, pending M3) shows no stage that adds it. What remains is a 10.8 dB (LLE vs default) offset plus an 8.3 dB hole in `--piano-slew-fw`, both measurable.
- Do not add a +13 dB constant to the slew path: it would fit the clip gain, not a firmware word (D22).

## Follow-ups

1. M1, M2, M3 above; M2 and M3 need no new hardware.
2. Why `--piano-slew-fw` is 11.7 dB under the LLE SMP lane at velocity 100 (the oracle replay of D68 used Velvet / four velocities; Astoria's stroke level and rate word are not checked).
