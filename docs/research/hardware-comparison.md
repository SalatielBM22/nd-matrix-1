# Hardware clip vs fast engine vs exact LLE engine: procedure and first results

- **Checked:** 2026-11-28
- **Sources (local, never committed):** `.reference/NEW NORD STAGE 4 - PROGRAMAS PRESETS DEMO (PART A) [_zksT69H30c].webm`, factory bank `Nord Stage 4 Factory Restore RevK v1.66.ns4b`, OS v1.66 images (`target/fw_unpacked/`, `target/DSP/`), Transkun note stream of PR 381 (piano segment only; its values are copied into the spec). Code: `tools/hw_compare.py`, `tools/hw_compare_core.py`, `crates/nord-tools` bins `audio_compare` ([audio-compare](../specs/audio-compare.md)) and `lle_engine_run` ([lle-engine](../specs/lle-engine.md)), `ns4 render-patch`. Spec of the segments: [data/hw_compare_segments.json](data/hw_compare_segments.json). Earlier work: [emulator-vs-hardware-audio](emulator-vs-hardware-audio.md), [grand-pad-vs-video](grand-pad-vs-video.md), [fx-chorus-hw-clip](fx-chorus-hw-clip.md), [lle-engine-run](lle-engine-run.md).
- **Question:** Can one documented command score the fast engine and the exact LLE engine against a real-hardware clip, which metrics survive a lossy clip of unknown level, and what do they say today?

Tags follow `.agents/rules/provenance-in-code.md`. No audio, video, firmware or derived firmware table is committed; renders stay in `target/hwcmp/` (git-ignored).

## 1. Short answer

| Item | Result |
|---|---|
| Workflow | `tools/hw_compare.py` cuts a clip out of the demo video, renders the same notes with `ns4 render-patch` (fast) and `lle_engine_run` (exact), resamples the LLE host buffer 43,402.34375 Hz to 48 kHz, cuts all three to the scored window and scores fast and LLE against the clip with `audio_compare`. 30 unit tests, synthetic signals only |
| Fast engine against hardware | scored on 4 segments, level-free spectral shape error 2.1 to 9.8 dB (section 5) |
| **LLE against hardware** | **cannot be scored: the LLE engine renders digital silence** for every segment (host buffer 0 of N frames non-zero, every node input and output 0.0, `lle_engine_run` stage telemetry). This is the known gap of [lle-engine-run](lle-engine-run.md), reproduced here on the real OS v1.66 images; `audio_compare` reports `gap_test_silent` |
| Lossy codec | libopus at 32 kbit/s moves the shape score by at most 0.93 dB and the level by 0.11 dB on all four clips (section 3), so the codec is not what limits the comparison. What limits it: unknown gain, unknown notes and velocities, controls we cannot see |
| Decision | none changed. No fast-vs-LLE ranking exists until the LLE engine produces audio |

## 2. Inventory of real-hardware audio

| Source | Audio | Content | Usable for engine comparison |
|---|---|---|---|
| `NEW NORD STAGE 4 - ... (PART A) [_zksT69H30c].webm` | Opus, 48 kHz stereo, 2461.06 s (41 min), AV1 video | 67 program changes (A:11 to A:88, some revisited) played live, one program per 5 to 60 s; program names read from the OLED ([data/video_part_a_programs.json](data/video_part_a_programs.json)); piano, B3 / Vox / Pipe / Farfisa organs, synth leads and pads | **yes**, the only long hardware recording. Lossy, unknown output level and room, performer knob moves, notes not known (estimated from the audio) |
| `chorus-nord-vs-ultimate-pianos2/clip.mp4`, `L.wav`, `R.wav` | AAC 44.1 kHz, 41.77 s; `L.wav` mono = Nord Mod 2 CHOR on a piano, `R.wav` = Kontakt chorus | one sustained note (F2) plus chords, no dry reference | FX chorus only ([fx-chorus-hw-clip](fx-chorus-hw-clip.md)) |
| `DSoundman-course/*.webm`, `.mp4` | 15 files (7 webm tutorials, 1 mp4, subtitles) | tutorials with speech over the playing | no: speech over the notes, no program list |
| `UP2_chorus_render/*.wav` | PCM 16, 44.1 kHz stereo, 12.2 s each, 7 files | renders of the Kontakt UP2 chorus at set Rate / Amount (not hardware) | no: third-party plugin, not the keyboard |
| `Ultimate Pianos 2 Library`, `Ultimate Stage Pianos HD` (about 48 GB and 6.6 GB) | NCW / NKX samples recorded from the Nord (`tools/ncw.py` exports WAV) | piano samples per key and velocity | potentially the best piano reference (single notes, velocity layers, no room), not yet exported; third-party samples, local only |
| `UP2_oracle/`, `USPHD_oracle/` | **no audio**: `arrays.csv`, `zones.csv`, `catalog.csv`, `up2_script.ksp`, `nki_decoded.bin`, `nkr/` | decoded Kontakt script, zone and resource tables of the two libraries | no: metadata about sample libraries, not renders |

So "oracle" in `UP2_oracle` and `USPHD_oracle` means a decoded third-party library, not an LLE render. The only real-keyboard recordings usable now are the Part A video and, for one effect, the chorus clip.

## 3. Procedure

```powershell
cargo build --release -p nord-tools --bin lle_engine_run --bin audio_compare
cargo build --release -p nord-core --bin ns4
# image dir of nord_lle::load (see docs/specs/lle-engine.md, AGENTS.md "Local reference data")
python tools/ns4_dsp_ldr.py target/DSP/dsp_image_0_FX.bin  --sram target/lle_img/FX
python tools/ns4_dsp_ldr.py target/DSP/dsp_image_1_PNO.bin --sram target/lle_img/PNO
python tools/ns4_dsp_ldr.py target/DSP/dsp_image_2_ORG.bin --sram target/lle_img/ORG
python tools/ns4_dsp_raw.py target/DSP/dsp_image_3_SY1SY2.bin --sram target/lle_img/SY/core1_sram.bin
python tools/ns4_dsp_raw.py target/DSP/dsp_image_4_SMP.bin    --sram target/lle_img/SMP/core1_sram.bin
# arm/: copy bank0_CODE.bin and bank0_SRAM.bin from target/fw_unpacked/
python tools/hw_compare.py --video ".reference/NEW NORD ... [_zksT69H30c].webm" `
  --backup ".reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b" --workdir target/hwcmp/run `
  --out target/hwcmp/results.json [--only ID ...] [--skip-lle] [--codec-floor 128k 32k]
```

Per segment of `hw_compare_segments.json` the tool does:

1. **Clip.** `ffmpeg -ss at_s -t duration_s -vn -ac 2 -ar 48000 -c:a pcm_f32le` (audio only, fast seek).
2. **Notes.** Notes (`midi`, `onset_s`, `offset_s`, optional `velocity`) and optional sustain-pedal points are written as the `ns4 render-patch --events` document; the same notes become `--note-on TICK:NOTE:VEL` and `--note-off TICK:NOTE` for `lle_engine_run` (`tick = round(t * 24000)`, ASSUMED: tick 0 is clip time 0). The binary has no pedal option, so the pedal reaches the fast engine only.
3. **Fast render.** `ns4 render-patch "<program>" --backup <bank> --events ev.json --velocity 100 --wav fast.wav` (default flags; a segment may add `flags`).
4. **LLE render.** `lle_engine_run --dir target/lle_img --runs 1 --ticks ceil(duration * 24000) ... --wav lle_raw.wav`, then a numpy windowed-sinc resample (32 taps, Kaiser beta 8, ASSUMED adequate; scipy is not a project dependency) by the exact ratio 48000 / 43402.34375 (= 12288/11111, `LLE_FRAME_RATE_HZ`) to 48 kHz. The binary writes the truncated integer rate (43402) into the WAV header, so the tool resamples from the exact constant. Slower than real time (minutes per clip).

**Cached files.** Exactly two outputs are reused when they exist: `hw.wav` (`extract_clip`) and `lle.wav` (`render_lle`; `lle_raw.wav` and `lle.log` are only written by the run that makes it). Neither reuse compares the spec, notes, program or binaries with what produced the file. After changing a segment (`at_s`, `duration_s`, `notes`), the program or the LLE binary or images, delete the segment's directory under `--workdir` (or the stale file) before the next run; otherwise the score uses the old audio. The fast render, the window cuts and the scores are always recomputed.
5. **Score.** Clip and render are cut to `window_s` (same length by construction; `--search-lag 480` = 10 ms) and passed to `audio_compare`; the JSON report is reduced to the columns below.

### Metrics that survive a lossy clip of unknown level

| Metric | Survives? | Why | Use |
|---|---|---|---|
| **Shape error**: mean `|diff - mean(diff)|` over third-octave bands 100 Hz to 8 kHz where both levels exceed -80 dB (`shape_mean_abs_db`) | yes | a pure gain offset cancels; Opus keeps the spectral envelope below 8 kHz | headline score, lower is better |
| **Tilt**: slope of `diff` against `log2(f)` (`tilt_db_oct`) | yes | same, and it names the direction (positive = emulator brighter) | where the shape error comes from |
| Absolute level (`rms_diff_db`) | codec yes, recording no | the gain between the keyboard output, the video and our `render-patch` is unknown; velocity and master level are unknown | context only; the spread across engines is meaningful, one value is not |
| Null depth, correlation, lag | codec mostly (corr 0.99 at 32 kbit/s), recording no | room, performer and different phase of a sustained tone: corr is 0.05 to 0.42 against the emulator | not scored |
| Attack time, decay slope, T60 | partly | the window cut inside a steady note gives an edge artefact (a flat render read -26 dB/s) | JSON only; use on a window that starts at the note onset and ends at the release |
| Above 8 kHz | no | the video audio is low-passed (hardware -69 to -74 dB re RMS there, [emulator-vs-hardware-audio](emulator-vs-hardware-audio.md)) | excluded |

**Codec floor** (`--codec-floor 128k 32k`, clip vs its own libopus re-encode, EMPIRICAL, one codec, not the YouTube chain):

| Segment | 128k shape / level / corr | 32k shape / tilt / level / corr |
|---|---|---|
| piano_chord | 0.05 / -0.01 / 0.9992 | 0.41 / 0.00 / -0.11 / 0.9897 |
| lead_note | 0.22 / -0.01 / 0.9990 | 0.93 / -0.20 / 0.03 / 0.9888 |
| pad_chord | 0.02 / 0.00 / 0.9991 | 0.16 / 0.09 / 0.01 / 0.9907 |
| farfisa_chord | 0.02 / 0.02 / 0.9996 | 0.08 / 0.01 / 0.04 / 0.9904 |

The codec costs at most 0.93 dB of shape error and 0.2 dB of tilt; shape errors above about 1 dB are the instrument, the notes or the room, not the codec.

## 4. Segments

Chosen by a stationarity scan of the Part A audio (low log-spectral flux for 1.3 s or more, 50 ms hop, band 80 Hz to 5 kHz) so each window is one sustained sound; the program is checked in the factory `.ns4p` to be a single, unsplit section (`split_enabled` false, `section_enable_i` 2 piano, 1 synth, 4 organ; `ns4 convert --to-json`).

| Id | Program (OLED) | Clip | Window | Notes played | Note source | Tag |
|---|---|---|---|---|---|---|
| piano_chord | A:61 Velvet Grand (piano, no FX) | 1708.0 s, 2.35 s | 0.88 to 2.30 s | E2 C3 E3 G3 C4 chord at 0.89 s (velocities 45 to 80), two earlier G3, pedal points | Transkun stream with velocity and pedal | EMPIRICAL (transcription) |
| lead_note | A:87 Smooth Lead (synth Triangle LP24) | 2420.0 s, 2.5 s | 0.7 to 2.2 s | A3 (57), one note | audio detection, video support 0.75; peaks 220 and 437 Hz | EMPIRICAL |
| pad_chord | A:76 Oo Pad Whl (synth SUPER LP24 208 Hz) | 2156.5 s, 9.7 s | 1.0 to 9.0 s | Eb2 Bb2 Eb3 G3 Bb3 D4 chord (peaks 78 117 155 196 234 294 Hz) | spectral peaks only; a single low note with harmonics is the other reading | ASSUMED |
| farfisa_chord | A:64 Tiny Transistor (organ Farfisa, Small II amp, reverb) | 1820.8 s, 1.9 s | 0.45 to 1.75 s | A4 + C5 (peaks 440 and 523 Hz) | spectral peaks | ASSUMED |

Rejected: **A:74 B3 Old Forest** (stationary A minor chord, 2078 s). The program is a split (`split_points 41 60 77`) with organ B one octave up and a synth section, so the chord crosses zones and no single-sound reading exists; the emulator's strongest peaks (131, 165, 392 Hz) did not match the clip's (220, 261, 330 Hz). No clean B3 sustained chord was found in Part A; the B3 needs the controlled recording of section 7.

## 5. Results

Run 2026-11-28, `main` @ `21f199a2` plus this branch, one run per segment. Columns: shape = level-free spectral shape error (dB), tilt (dB per octave, positive = emulator brighter), level = emulator RMS minus clip RMS (dB, **not meaningful alone**), corr = alignment correlation (not scored).

| Segment | Fast engine: shape / tilt / level | LLE engine (exact) |
|---|---|---|
| piano_chord | **2.10** / -0.69 / -3.15 | silent: 101,996 of 101,996 host frames are zero, status `gap_test_silent`, no score |
| lead_note | 9.83 / +3.00 / -6.80 | silent: 108,504 frames, all zero |
| pad_chord | 5.05 / +2.30 / -0.66 | silent: 421,004 frames, all zero |
| farfisa_chord | 4.67 / +1.70 / -1.02 | silent: 82,464 frames, all zero |

LLE-run facts (VERIFIED by the run, `lle.log` of each segment): ARM0 boots from OS v1.66, the seven DSP cores boot, the note-on and note-off go through the UART2 ring, the run ends without a fault, and every node input and output peak is 0.0 with 0 non-finite words (for example the 2.35 s piano run: 56,400 ticks, digest `2d190e5d696622cf`). The ARM ran its factory-EEPROM default program, not the segment's program: the helper does not build an EEPROM image with the recalled program yet, which only matters once the engine makes sound.

Reading of the fast-engine numbers (EMPIRICAL; one clip each, estimated notes, so each is a pointer, not a verdict):

1. **Piano is the closest** (2.1 dB shape, tilt -0.7), in line with the earlier ranking (`piano_dry` 2.70, [emulator-vs-hardware-audio](emulator-vs-hardware-audio.md)). Replaying the transcribed velocities and pedal gives level -3.2 dB. The envelope of this window reads T60 3.6 s (clip) against 6.8 s (render): the emulated chord rings longer, but the window covers the release and a pedal change, so it is a lead, not a measurement.
2. **Lead is the worst** (9.8 dB, emulator +3.0 dB/octave brighter, -6.8 dB level). The hardware clip holds A3 plus content at 146, 186, 278, 370 Hz that a single-note render does not have (the lead may be played with a second voice or the program adds unison/detune); the render is a clean harmonic series of 220 Hz.
3. **Pad** 5.1 dB shape, emulator brighter by 2.3 dB/octave: the 208 Hz LP24 of the pad is less closed in the emulator than on the keyboard, or the chord is wrong.
4. **Farfisa** 4.7 dB, tilt +1.7 dB/octave: consistent with the "3 to 5.5 dB brighter above 3 kHz" pattern of three earlier clips ([emulator-vs-hardware-audio](emulator-vs-hardware-audio.md)).

All four fast scores include note-identity errors; the shape score cannot separate "wrong note" from "wrong timbre", which is the main reason section 7 asks for a controlled recording.

## 6. Tags

| Claim | Tag |
|---|---|
| The LLE engine renders silence for these segments (OS v1.66, factory EEPROM, `lle_engine_run` at `21f199a2`) | measured by the run (logs in `target/hwcmp/run/*/lle.log`), same cause as [lle-engine-run](lle-engine-run.md) |
| Codec floor of the shape score at most 0.93 dB | EMPIRICAL (libopus 32 kbit/s, 4 clips; the YouTube encode is not available) |
| Shape-error values of the fast engine | EMPIRICAL (notes, velocity (100 where unknown) and window chosen by us) |
| The tick-to-clip-time mapping (tick 0 = clip 0) and the 12288/11111 resample ratio | ASSUMED (tick) / VERIFIED by arithmetic (ratio, `LLE_FRAME_RATE_HZ`, tested) |
| Band range 100 Hz to 8 kHz, floor -80 dB | EMPIRICAL / ASSUMED (tool conventions, no hardware evidence yet) |

No provenance tag in `crates/` was changed or upgraded.

## 7. What cannot be decided from the video, and the recording to make

Undecidable from Part A: the played notes and velocities (only estimated), the output gain, the knob and wheel state during the clip (cutoff, drawbars, Leslie speed), the room and speaker chain, and sustain-pedal state for synth and organ. One long clip cannot separate these from an engine error.

**Controlled recording (owner, about 30 minutes):**

| Setting | Value |
|---|---|
| Path | Nord main L/R outputs (balanced) into an audio interface line inputs, 48 kHz / 24-bit WAV, interface input gain fixed and written down, no processing, no limiter; one take of a 1 kHz sine at a known level through the same interface path to calibrate dBFS to dBu |
| Keyboard | factory restore (or `Init`) state: all effects (reverb, delay, mod, EQ, compressor, amp) off, Master Level and Output Gain at a marked position (say 12 o'clock), mono output off, split off, Touch default; write down the OS version (1.66) |
| Control | notes sent by **MIDI from the DAW** (USB or DIN) so the note and velocity are exact; MIDI file kept with the audio; sustain pedal CC64 only where named |
| Piano | program Grand (White Grand XL, string resonance on, pedal noise off, dynamics normal): C4 at velocities 20, 40, 64, 100, 127, each held 4 s then released, 10 s apart; then A0, C2, C6 at 64; then the chord of piano_chord at the same velocities |
| B3 organ | drawbars 888000000, Leslie off, percussion off, vibrato off, key click default: C3 held 4 s, then A minor (A3 C4 E4) 4 s; then drawbars 800000000 and 008000000 |
| Synth lead | Init synth: Basic Saw, LP24 filter, cutoff fully open then 1 kHz, resonance 0, amp envelope A 0 / S max, unison off: A3 at velocity 100 held 4 s, then the same with unison on |
| Synth pad | the Oo Pad Whl program untouched (wheel at rest): one note Eb2 at velocity 64 held 8 s (a single note first, then the chord) |
| Repeat | every take twice (repeatability), plus 5 s of silence at the start and end (noise floor) |

With that recording `audio_compare` can use the full metric set (null depth and lag too), and each LLE render gets one exact reference to the sample.

## 8. Implications

- The fast engine can be ranked against hardware with the level-free shape and tilt scores; the first values (2.1 to 9.8 dB) say the lead and the pad filters (brighter) are the largest candidates, piano the smallest.
- No exact-vs-fast statement is possible until the LLE engine makes sound. The earlier explanation (a missing ARM-side key-flag and weight writer) is stale: `keybed-link.md` (PR #738, not yet on `main`) finds UART2 is a MIDI input, a note-on adds no ARM-to-DSP message, and the piano key handler stops because the sound object is never bound while the sample load is stubbed (see also [lle-engine-run](lle-engine-run.md), [pno-full-pass](pno-full-pass.md)); until then `hw_compare.py` returns `gap_test_silent` for every LLE row, and that is the guard that stops a silent render from being mistaken for a match.
- The golden-audio digest tests (cloud session) and this workflow are complementary: digests catch change, this workflow measures distance to the keyboard.

## 9. Follow-ups

1. Make the LLE engine audible (bind the sound object / load the sample path, see `keybed-link.md` on PR #738), then re-run `hw_compare.py`; no code change is needed.
2. Build an EEPROM image with the segment's program recalled (`tools/arm_program_load.build_image`) and let the helper copy it to `arm/eeprom.bin`.
3. Add `--pedal` to `lle_engine_run` (the piano clip needs CC64).
4. Record section 7, add its segments to `hw_compare_segments.json`.
5. Export a few UP2 NCW samples (C4 at four velocities) as a hardware piano reference without room or codec; third-party samples, local only.
6. Find a clean B3 chord segment, or confirm the Old Forest zone handling in the fast engine.
