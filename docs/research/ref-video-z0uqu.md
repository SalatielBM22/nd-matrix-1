# Second hardware reference video (Muziekbundel Bank A demo, `z0UQuhlwkWI`): program map, piano and B3 clips against the emulator, Boxxx kick and Dual Gates gaps

- **Checked:** 2026-12-18
- **Sources (local, never committed):** `https://www.youtube.com/watch?v=z0UQuhlwkWI` ("Nord Stage 4: Bank A Sounds Demo | All Factory Programs", Muziekbundel.nl, 29 min 15 s, 1080p, whole Bank A then B:11 to B:25), saved in the git-ignored `.reference/ref-video-z0uqu/` (`z0UQuhlwkWI.webm` audio 25.7 MB, `z0UQuhlwkWI.video.mp4` 383 MB, a stream-copy mux `z0UQuhlwkWI.mkv` 409 MB, `z0UQuhlwkWI.info.json`; downloaded with `yt-dlp --no-playlist`, treated as untrusted data); Transkun 2.0.1 ([piano-transcription](piano-transcription.md) s1 environment); `tools/video_ref.py scenes`; `tools/emu_vs_hw.py --events-from`; `ns4 render-patch` (release, this branch); `Nord Stage 4 Factory Restore RevK v1.66.ns4b`. Numbers only in [data/ref_video_z0uqu_results.json](data/ref_video_z0uqu_results.json), [data/piano_events_z0UQuhlwkWI.json](data/piano_events_z0UQuhlwkWI.json) (7,478 notes, 508 pedal events), [data/video_z0uqu_programs.json](data/video_z0uqu_programs.json), [data/ref_video_z0uqu_segments.json](data/ref_video_z0uqu_segments.json). Issue 940 (`ymatrix1/nd-matrix-1`) only says "Nice reference video, will try to add to the hardware analysis". Method: [piano-transcription](piano-transcription.md), [emulator-vs-hardware-audio](emulator-vs-hardware-audio.md), [organ-piano-balance](organ-piano-balance.md) s9 and s10.
- **Question:** the owner reported that two presets of this video do not sound like the plugin, A:28 Boxxx ("missing the kick sample", written A29 in the report; the OLED shows A:28) at 6:05 and A:17 Dual Gates at 3:12. Can the video be used like the Part A video (`_zksT69H30c`) to measure the gap per program, and what do the two reported presets show?

Tags per `.agents/rules/provenance-in-code.md`. Same pipeline as Part A on both sides (hardware slice and emulator render), so the analysis bias cancels; the audio is lossy YouTube audio, the hardware side is **mono** (stereo width 0.00 in every clip), the performer is not the Part A performer, and nothing from the video (audio, frames, clips) is committed. No default and no engine code changed (D22).

## 1. Short answer

| # | Finding | Tag |
|---|---|---|
| 1 | **The video is usable like Part A.** The OLED is readable at 1080p (`video_ref.py scenes`, 220 stable segments at a 1 s step), every program A:11 to A:88 plays in order, 64 programs from 0 to 1517 s, then B:11 to B:25 to 1755 s. The map is [video_z0uqu_programs.json](data/video_z0uqu_programs.json) (start of the first stable segment, +-1 s; A:11 assumed at 0, first segment starts at 19 s) | EMPIRICAL (names read by eye from OLED crops) |
| 2 | **The description list has two errors against the OLED**: A:25 is **Sidechain Whl II** (the list says Super Saw) and A:15 is **String Quintet** (the list says Strings Quintet). The other 62 Bank A names match | EMPIRICAL |
| 3 | **Two programs shown on the hardware are not in the v1.66 factory backup**: A:41 **Bright Imperial** and A:45 **Hybrid Brass II** (the backup has `Astoria Grand` and `Supreme Mdrn Whl` under Bank A instead). Bright Imperial cannot be rendered from the backup, so no A:41 clip. Possible cause: the hardware in the video runs a newer factory set than the v1.66 restore file | EMPIRICAL (backup `--list` against the OLED map); cause ASSUMED |
| 4 | **Piano clips (6 programs, default engine, Transkun notes and pedal): gap score 1.5 to 5.8** (lower is better; Part A same programs: Felt Upright 1.55, White Grand 1.12, Pearl Upright 1.19, Velvet Grand 2.91). Same program, other performer and take: Felt Upright 4.55 (was 1.55), White Grand 1.50, Pearl Upright 2.72, Velvet Grand 2.79. The weak bands are presence and brilliance on Felt Upright (-7.1, -8.3 dB) and Midnight Upright (-10.3, -12.2): the emulator is darker | EMPIRICAL (one clip each) |
| 5 | **B3 clips (4 programs): scores 3.6 to 10.4, all with too much sub and too little attack**: sub +6.3 (Chords n Solo), +20.9 (Jazz Split), +13.8 (Shade), +17.6 (Old Forest) dB relative; attack 22 to 38 ms against 54 to 66 ms on the hardware. The `b3wheels` and `routing` variants gave the same numbers as `default` in this build | EMPIRICAL (one clip each; the flags equal default is an observation, not explained) |
| 6 | **A:28 Boxxx: the kick is there in time and 25 dB too weak; the whole synth section is 30.6 dB under the clip (s4.1).** Low band (20 to 120 Hz) of the 30 s clip: hardware -20.0 dBFS, emulator -45.5; the envelope period is 0.54 s on the hardware and 0.53 s in the emulator (the program tempo is 112 BPM, quarter note 0.536 s), so the arpeggiator pattern runs at the right rate. Relative band delta sub -10.6 dB, RMS -15.7 dB (whole clip -16.0 against -36.8 dBFS, a 20.8 dB gap); T60 5.2 against 10.5 s. The program has no sample for the kick (below) | EMPIRICAL (one clip) |
| 7 | **A:17 Dual Gates: the emulator is 14 dB quieter and has almost no top end.** RMS -29.1 against -43.2 dBFS; presence -31.5 dB, brilliance -15.3 dB, mid -12.8 dB relative; 3 to 8 kHz -64.9 against -94.3 dBFS. The gate patterns are 16-step, 274 BPM arp rate, so the rhythm may differ too (the arp period was not matched: autocorrelation 1.5 s on the hardware, 0.25 s in the emulator, peaks 0.24 and 0.26, weak) | EMPIRICAL (10 s clip) |

## 2. How the video was processed

| Step | Tool | Result |
|---|---|---|
| Audio, video | `yt-dlp --no-playlist` (the URL carried `list=RDz0UQuhlwkWI`, ignored); subtitles refused (HTTP 429), none used | 4 files in `.reference/ref-video-z0uqu/` |
| Program map | `tools/video_ref.py scenes` at 1 s step, then the OLED crop of each of the 220 segment starts viewed in 4 mosaics (names read by eye, no OCR) | 64 Bank A programs + 13 of Bank B (B:11 to B:25, the video ends at B:25 Str Big Band II) |
| Notes | `tools/transcribe_clip.py run` (Transkun 2.0.1, CUDA, 44.1 kHz mono) on the whole soundtrack | 7,478 notes, 508 pedal events; **piano model only**: organ, synth and arpeggiator passages give junk notes (s5) |
| Clips | `tools/emu_vs_hw.py --events-from` with [ref_video_z0uqu_segments.json](data/ref_video_z0uqu_segments.json) (13 segments, 10 to 40 s inside each program's OLED window); replay at the transcribed velocities and pedal | [ref_video_z0uqu_results.json](data/ref_video_z0uqu_results.json) |
| Kick check | 20 to 120 Hz envelope (10 ms RMS) of the hardware and emulator WAVs: level, autocorrelation period | `kick_analysis` in the same JSON |

The agy listening step of the A:11 analysis ([organ-piano-balance](organ-piano-balance.md) s10) was **not** run: the notes, bands and levels above are measured; nothing here comes from a language model listening.

The `vel-88` variants of the piano rows are not reported: the segment file did not carry a `velocity` key, so they equal `default` (the rows were removed from the results JSON).

## 3. Per clip table (default engine, emulator minus hardware)

Band deltas are relative to each signal's total (dB), RMS is absolute (dB, includes the unknown video gain and the YouTube loudness), `air` (8 to 20 kHz) is not scored. Score = mean absolute band delta below 8 kHz, lower is better.

| Clip | Program (OLED start s) | sub | low | mid | pres | brill | RMS | attack hw / emu ms | score |
|---|---|---|---|---|---|---|---|---|---|
| zq_felt 50 s, 30 s | A:13 Felt Upright (46) | -5.0 | -1.7 | -0.6 | -7.1 | -8.3 | -11.1 | 51.0 / 42.9 | 4.55 |
| zq_white 228 s, 25 s | A:21 White Grand (226) | -2.3 | -1.0 | -0.4 | -0.8 | -3.0 | -6.2 | 47.9 / 39.8 | 1.50 |
| zq_pearl 270 s, 13 s | A:23 Pearl Upright (269) | -5.3 | +0.2 | +1.4 | -0.8 | -5.9 | -9.3 | 53.2 / 50.9 | 2.72 |
| zq_midnight 809 s, 13 s | A:51 Midnight Upright (808) | -3.2 | -2.2 | +0.9 | -10.3 | -12.2 | -7.0 | 48.3 / 33.9 | 5.76 |
| zq_velvet 986 s, 26 s | A:61 Velvet Grand (984) | -1.6 | -0.2 | -0.4 | -2.4 | -9.4 | -7.6 | 57.9 / 50.7 | 2.79 |
| zq_shimmer 1026 s, 40 s | A:63 Shimmer Upright (1024) | +1.5 | -1.1 | -1.1 | -3.2 | +1.7 | -8.2 | 57.3 / 41.0 | 1.73 |
| zq_b3_chords 85 s, 33 s | A:14 B3 Chords n Solo (83) | +6.3 | -1.2 | 0.0 | -4.8 | +6.0 | -9.4 | 65.8 / 37.8 | 3.64 |
| zq_b3_jazz 285 s, 13 s | A:24 B3 Jazz Split (284) | +20.9 | +1.0 | +1.3 | -0.5 | +28.4 | -7.6 | 59.5 / 26.5 | 10.43 |
| zq_b3_shade 872 s, 15 s | A:54 B3 Shade (870) | +13.8 | +1.8 | -2.5 | +4.0 | +14.2 | -0.7 | 58.7 / 26.4 | 7.27 |
| zq_b3_oldforest 1264 s, 12 s | A:74 B3 Old Forest (1262) | +17.6 | -0.3 | -6.4 | +1.9 | +2.5 | -6.0 | 53.8 / 22.1 | 5.74 |
| zq_vox 1432 s, 10 s | A:84 Vintage Vox J3 (1431) | +7.5 | +6.9 | +0.2 | -11.9 | -15.6 | -6.8 | 46.3 / 38.4 | 8.44 |
| zq_dualgates 192 s, 10 s | A:17 Dual Gates (190) | +4.9 | +0.6 | -12.8 | -31.5 | -15.3 | -11.8 | 46.7 / 42.0 | 13.01 |
| zq_boxxx 365 s, 30 s | A:28 Boxxx (359) | -10.6 | -3.2 | -3.3 | -8.4 | -1.7 | -15.7 | 46.9 / 30.0 | 5.43 |

The `piano-chain` variant raised the piano RMS by 1.6 to 2.7 dB on the six piano clips (compare [piano-bus-scale-end-to-end](piano-bus-scale-end-to-end.md)) and changed no scored band by more than 2.6 dB. The RMS column is negative everywhere: the emulator is 0.7 to 15.7 dB under the clip, mean about -8 dB over the 13 clips. The video gain is unknown, so this is the same kind of evidence as the Part A level offsets, not a level calibration.

## 4. What Boxxx and Dual Gates contain (VERIFIED, `ns4 inspect --json` of the v1.66 backup files)

| | A:28 Boxxx | A:17 Dual Gates |
|---|---|---|
| Sections (`section_enable_i`) | 3: piano + synth, organ off | 1: synth only |
| Piano | layer A Electric model 7, level 1.0, Reverb/delay FX | off |
| Synth layer A | Saw, `Ladder24` **cutoff 35 Hz**, resonance 0.85, filter env amount 0.58, filter decay 68 ms, amp decay 340 ms; arp on, 94 BPM | SuperSaw, Lp24 131 Hz, 16-step pattern, arp 274 BPM, filter LFO |
| Synth layer B | FM Saw, BandPass 622 Hz, arp on (mode 1, zigzag) | Saw +1 octave, Lp24 156 Hz, 16-step pattern |
| Synth layer C | Saw, BandPass 7.9 kHz, amp decay 61 ms, **16-step pattern on** | off (enable mask II = 3) |
| Samples | `sample_id` is set on every layer but every layer uses an analog oscillator (`osc_type` 0) or FM (layer B, `osc_type` 1), no sample oscillator | none |
| Tempo | 112 BPM | not read |

So the "Kick" of Boxxx is not a stored sample in this program file: it is the layer A saw through a 35 Hz resonant 24 dB ladder pinged by a 68 ms filter envelope (ASSUMED reading: a low resonant ping is how a kick is built on a synth; the file does not label it), with a hat-like band-pass layer C and a pattern on top. The emulator reproduces the arpeggiator timing (period 0.53 against 0.54 s) but the low band is 25 dB under the hardware. First reading: the ladder filter at a very low cutoff with high resonance; s4.1 weakens it (the gap is the level of the whole synth section). That is a hypothesis: the clip also carries the electric piano (Transkun's velocities replayed), the layer levels and the FX, and the 30 s of arpeggiated chords are driven by Transkun notes, which are not the keys the performer held.

### 4.1 Boxxx per layer (added after the first run)

Same 365 s, 30 s clip, emulator variants that switch sections and layers off through program edits (`zq_boxxx_layers`, emulator minus hardware, band deltas relative to each signal, RMS absolute, `default` engine unless named). Two note sources: the Transkun stream (short melody notes, median 0.18 s, so the arpeggiator layers only run while a key is down) and a synthetic held chord C2, C3, G3 for 31 s (an arpeggiator test, not the performer's keys).

| Variant | sub (Transkun / held) | RMS dB (Transkun / held) | Reading |
|---|---|---|---|
| default | -10.6 / -0.5 | -15.7 / -14.7 | the mix is the electric piano plus very little synth |
| piano only (`section_enable_i` 2) | -10.5 / -0.4 | -15.9 / -14.8 | equals `default` within 0.2 dB: the synth adds nothing audible |
| synth only (`section_enable_i` 1) | -14.1 / -11.3 | -30.6 / -30.6 | the whole synth section is 30.6 dB under the hardware clip, whatever the notes |
| layer A only (the 35 Hz ladder "kick") | -6.4 / +0.6 | -38.4 / -42.7 | energy is all low band, 38 to 43 dB under the clip |
| layer B only (FM, band-pass 622 Hz) | -27.9 / -20.5 | -32.6 / -32.3 | |
| layer C only (7.9 kHz band-pass "hat") | -63.0 / -64.3 | -37.7 / -36.3 | all brilliance and air |
| `--synth-fw-filter` / `--synth-oracle` / `--firmware-fx` | -8.4 / -0.1, -10.5 / -0.4, -9.5 / -1.1 | -15.5 / -14.4, -15.8 / -14.8, -15.4 / -14.6 | none moves the level; `--firmware-all` equals `--firmware-fx` |

Reading (EMPIRICAL, one clip, so not a cause): the sub gap of 10.6 dB in the first run came mostly from the melody notes; with held notes the sub band relative to the total is within 1.1 dB. What stays is an **absolute level gap of the synth section: 30.6 dB under the hardware clip with the same value for both note sets**, and no firmware flag changes it in the **full mix** (the flag rows above are full-mix runs: the flag variants do not include the `synth_only` section edit, so they do not show whether a flag changes the synth-only gap; PR 944 measures synth-only flag variants). That is the size of the known synth gap of [emulator-vs-hardware-audio](emulator-vs-hardware-audio.md) (synth 14.6 dB under the median engine) plus whatever the hardware adds here (the arpeggiated layers at a `Boxxx` layer mix 0.53, 0.66, 0.53 and the program FX). It points at the synth layer level and the program mix, not at a missing sample and not at the 35 Hz filter. The earlier suspicion in s4 (resonant ladder) is therefore **weakened**, not confirmed.

**Two RMS measurement families (do not subtract one from the other).** (a) Section 3 and s4.1 report the `emu_vs_hw.py` RMS delta, emulator minus hardware, per clip (Boxxx -15.7 dB, Dual Gates -11.8 dB, Transkun notes). (b) `kick_analysis` in the results JSON comes from a separate script on the `cmp2` renders: absolute dBFS of the whole WAV, hardware 30.0 s and emulator 31.0 s (the render keeps one extra second of tail), so Boxxx is -16.0 against -36.8 dBFS (20.8 dB) and Dual Gates -29.1 against -43.2 dBFS (14.1 dB). The two families use different note streams and trimming; the difference (for Boxxx 5.1 dB) was not isolated, so both are reported and neither replaces the other.

### 4.2 Real keys and an AI listening opinion (added 2026-12-18)

**Real keys.** `video_ref.py notes` at 06:05 for 30 s found 447 audio notes and 87 confirmed by the fingertip detector: left hand MIDI 36 to 47 (mostly 43 and 44), right hand 62 to 84 (mostly 70 to 79), median duration 0.38 s. The agy run below also reports the left hand holding a low key and the right hand tapping. Replay of the confirmed keys (`boxxx_layers_video_confirmed_keys` in the results JSON): `default` RMS -7.3 dB, sub -1.5 dB relative, piano only equals `default` (RMS -7.3), **synth only -30.5 dB**, layer A only -40.4 dB. Three note sources (Transkun melody, held chord, confirmed keys) give synth-only -30.6, -30.6 and -30.5 dB: the synth level gap does not depend on the keys.

**Opinion of a language model (hypothesis, not a measurement).** The Antigravity CLI (`gemini-4-neon-medium`, through the agy MCP, read-only, isolated directory) was given the hardware clips with video and audio (Boxxx 365 s for 20 s, Dual Gates 192 s for 10 s) and 15 s mono WAVs of the emulator, plus the program facts of s4. A first run with the default model and audio only gave the same direction. Its words, with its stated basis; it ran before the instruction to use Python through `uv`, so its sample computations are not reproduced here:

| Claim | Basis stated | Check against s1 to s4.1 |
|---|---|---|
| Boxxx: a four-on-the-floor kick at 112 BPM on the hardware (autocorrelation lag 0.535 s, r 0.91), none audible in the emulator | listening and computation | Period matches (0.54 s hardware); "none audible" is consistent with synth only 30.5 dB under the clip |
| Boxxx: emulator 19.1 dB quieter overall (-37.0 against -17.9 dBFS); synth 11.8 dB under the full emulator mix | computation | Mine: -36.8 against -16.0 dBFS (20.8 dB) on the 30 s clip; the 15 s excerpt differs by 1.7 dB |
| Boxxx: hardware hat grid matches the emulator's 112 BPM grid; emulator brighter above 4 kHz relative to its own RMS (+5.4 dB) | computation | Not checked; the band table shows brilliance -1.7 dB relative, a different normalisation |
| Dual Gates: emulator 14.1 dB quieter (-43.2 against -29.1 dBFS), 2 to 4 kHz 26.7 dB darker, 25 to 120 Hz +12.6 dB | computation and listening | Level equals mine exactly; presence -31.5 dB is the same direction |
| Dual Gates: gate period 0.250 s on both, hardware gate steps sharper (0.120 s) | computation | Mine: autocorrelation 1.5 s against 0.25 s with weak peaks, not a match; open |
| Video: left hand holds a low key, right hand taps (Boxxx); both hands hold (Dual Gates); no panel change | watching | Consistent with the fingertip detector for Boxxx |

Reading: the opinion agrees with the measured direction (kick and synth weak, Dual Gates dark and 14 dB quiet) and adds no number that is not in s3; it is a reason to keep the synth-level hypothesis, not evidence of a cause.

### 4.3 Is the synth signal lost somewhere? Layer A sweeps (2026-12-18, no cause found)

Question from the owner: is there a code defect so that the synth does not arrive? Tests on Boxxx layer A alone (the kick), absolute levels in dBFS (hardware clip: 20 to 120 Hz -20.0 dBFS, total -16.0; `boxxx_layer_a_sweep_confirmed_keys` and `boxxx_layer_a_cutoff_sweep_held_chord` in the results JSON; emulator built from this branch, parameters changed by program edits, nothing in the code touched):

| Variant (layer A only, confirmed keys, arp on) | total dBFS | change |
|---|---|---|
| program values (level 0.53, cutoff 35 Hz, env 0.58, res 0.85) | -56.5 | |
| level 1.0 | -45.4 | +11.1 dB for 5.5 dB more level: the layer gain follows level squared |
| cutoff 100 Hz | -43.1 | +13.4 dB |
| cutoff 300 Hz | -67.4 | -10.9 dB (non-monotonic with the line above) |
| filter env amount 1.0 | -44.2 | +12.3 dB |
| resonance 0.3 | -63.0 | -6.5 dB |
| filter off | -58.3 | -1.8 dB |

Sustained held chord, arp and filter envelope off, resonance 0 (so only the cutoff moves): -47.7 dBFS at 35 Hz, -43.8 at 70 Hz, -39.4 at 140 Hz, -36.6 at 300 Hz, -35.4 at 1 kHz and -35.3 at 5 kHz: monotonic, saturating at the open-filter level, so the filter path passes signal. With resonance 0.85 the order flips between 140 Hz (-27.4) and 300 Hz (-46.0), the chord notes against the resonance peak (reading, not checked against the filter model).

Reading (EMPIRICAL, nothing changed): the signal is not lost in a path the sweeps can see; layer A's level reacts to every parameter. Even with the filter open and the notes sustained, one layer reaches -35 dBFS, 19 dB under the hardware **total**; the hardware kick sub band alone is -20 dBFS. What was **not** settled: the layer gain law (squared, s above) against the firmware, the amp envelope (decay 340 ms with no sustain: held keys decay, the arp retriggers), the filter envelope depth (`FILTER_ENV_OCTAVES`) and how the hardware pattern gates the arp. The next step is a firmware or LLE reference for one synth layer; the synth LLE lane is silent (s5), so the first candidate is the native `--synth-oracle` and firmware-law flags per layer against a sustained-note hardware clip with a known gain, which a demo video cannot give (a recording of Boxxx layer A alone, level and filter at known settings, is the clean test).

Follow-up of 2026-12-18: [boxxx-synth-level-decomposition](boxxx-synth-level-decomposition.md) localizes the gap (default stage oscillator row and P table +13.5 dB, Ladder24 cutoff law +16.3 dB on one hit, 33 against 20 Hz thump, hardware kick 41 Hz); no code defect found, nothing changed.

## 5. What this does not show

- **Single clips, one performer, one take each.** Scores for Felt Upright moved from 1.55 (Part A) to 4.55 here for the same program; a clip score of 4.5 is not a defect by itself.
- **Transkun is a piano transcriber.** For the B3, Vox, Boxxx and Dual Gates clips its notes are plausible, not the keys played (arpeggiator passages are held chords). The comparison there is spectral and level evidence, not a replay.
- **`b3wheels` and `routing` equal `default` to the digit on four B3 clips.** Either the flags do not change this render path in this build or the clip metric cannot see them; not investigated here.
- **LLE (firmware) comparison: tried, no signal.** `lle_golden` (release build of 2026-12-17, golden directory `C:/tmp/lledir6`, `make_program_eeprom.py` with the Boxxx `.ns4p`, 9,000 ticks): `pno-key` (the PNO/organ lane, Boxxx has the organ off) and `sy-key` (the SY synth lane) both end with peak 0 on `fx1`, `fx2` and the host (`sy-key` hash `188b427e07246fa5`). That is the documented state of `sy-key` ([golden-audio](golden-audio.md) s7 and s8: the ARM recall sets the sample flag but no voice reaches the SY), so there is **no LLE number for the synth layers** of Boxxx or Dual Gates and nothing here says whether the firmware has the missing level. Every row of this note is hardware against the native core. The piano lane of the electric piano would need a bound `.npno` (`pno-key` with a piano), not run.
- **The 8 to 20 kHz band is the YouTube low-pass** and is not scored.
- **Absolute level**: the video gain is unknown (s3).

## 6. Implications

1. The video adds hardware evidence for 12 programs that the Part A video covers only in part: Midnight Upright, Shimmer Upright, B3 Jazz Split, B3 Shade, B3 Old Forest, Boxxx and Dual Gates have a second source, and the whole of Bank A is now mapped to timestamps for further clips.
2. **Boxxx**: s4.1 shows the synth section 30.6 dB under the clip with no firmware flag changing it. Next: the layer levels and the synth bus level against the hardware (the cross-engine synth gap of [emulator-vs-hardware-audio](emulator-vs-hardware-audio.md)), with the performer's held keys instead of Transkun's. Nothing is changed here (D22).
3. **Dual Gates**: the top end is missing (3 to 8 kHz 29 dB under) while the level gap is 14 dB, a different symptom from Boxxx. **Cause found (2026-12-18, [dual-gates-cutoff-lfo](dual-gates-cutoff-lfo.md), D326): the default cutoff LFO depth law is about 50 times too small; opt-in `--synth-fw-env-law` takes the clip score from 18.79 to 3.62.** The 14 dB level gap was mostly the Transkun note source (-4.2 dB with the video-confirmed keys).
4. The B3 attack (22 to 38 ms against 54 to 66 ms on the hardware, four clips) was not compared with the Part A B3 attack rows here ([emulator-vs-hardware-audio](emulator-vs-hardware-audio.md)); check them before treating it as new.

## 7. Follow-ups

- Run Boxxx layer-by-layer (A, B, C, piano) against the hardware clip at 365 s and 391 s, and with the real held keys (read from the video with `video_ref.py notes`) instead of Transkun's notes.
- Clip the rest of Bank A (the synth, EP and guitar programs) with the same segment file; the OLED map gives the windows.
- Ask the owner for the exact Dual Gates passage and what sounds different (rhythm, brightness or level); the 10 s clip is the passage at 192 s.
- Establish whether the hardware in this video runs a newer factory set than the v1.66 restore file (Bright Imperial, Hybrid Brass II) and whether the Bank A programs of the OS update match the backup ([OQ56](../OPEN-QUESTIONS.md)).
- Decide whether the `video_ref.py` source registry should also carry the OLED program map (now a data file only).

## 8. Reproduce

```powershell
# run from the repository root; R is the git-ignored reference folder
$R = ".reference/ref-video-z0uqu"
New-Item -ItemType Directory -Force $R | Out-Null
yt-dlp --no-playlist -f bestaudio -P $R -o '%(id)s.%(ext)s' --write-info-json URL
# (also fetch the video stream, for example -f bestvideo -o '%(id)s.video.%(ext)s', and mux it, see below)
cd tools
python transcribe_clip.py run --media "../$R/z0UQuhlwkWI.webm" --name z0UQuhlwkWI --workdir W `
  --events-out ../docs/research/data/piano_events_z0UQuhlwkWI.json --device cuda        # venv with torch + transkun
python video_ref.py --json scenes "../$R/z0UQuhlwkWI.video.mp4" --step 1 > scenes.json
python emu_vs_hw.py --video "../$R/z0UQuhlwkWI.mkv" `
  --backup "../.reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b" `
  --ns4 ../target/release/ns4.exe --spec ../docs/research/data/ref_video_z0uqu_segments.json --workdir W `
  --events-from ../docs/research/data/piano_events_z0UQuhlwkWI.json --out result.json
```

The Boxxx layer, sweep and cutoff-sweep segments (`zq_boxxx_layers`, `zq_boxxx_sweep`, `zq_boxxx_cutsweep`) use other note sources than the Transkun stream, so run them one at a time with `--only` and their own `--events-from` (the command above passes the Transkun stream to every record):

| Segment | `--events-from` | Source |
|---|---|---|
| `zq_boxxx`, the other clips | `piano_events_z0UQuhlwkWI.json` | Transkun |
| `zq_boxxx_layers` (held chord run), `zq_boxxx_cutsweep` | [events_z0uqu_boxxx_held_chord.json](data/events_z0uqu_boxxx_held_chord.json) | C2, C3, G3 held 365 to 396 s, velocity 90 (synthetic, an arpeggiator test) |
| `zq_boxxx_layers` (real keys run), `zq_boxxx_sweep` | [events_z0uqu_boxxx_video_confirmed.json](data/events_z0uqu_boxxx_video_confirmed.json) | the 87 notes of `video_ref.py notes` at 06:05 for 30 s that the fingertip detector confirmed, velocity 90 |

```powershell
python video_ref.py notes "../$R/z0UQuhlwkWI.mkv" --at 06:05 --duration 30 --events-out boxxx_notes.json   # keep the events with confirmed true
python emu_vs_hw.py --video "../$R/z0UQuhlwkWI.mkv" --backup "../.reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b" `
  --ns4 ../target/release/ns4.exe --spec ../docs/research/data/ref_video_z0uqu_segments.json --workdir W2 `
  --only zq_boxxx_layers --events-from ../docs/research/data/events_z0uqu_boxxx_video_confirmed.json --out layers.json
```

`z0UQuhlwkWI.mkv` is a stream-copy mux of the video and audio files (`ffmpeg -i video.mp4 -i audio.webm -map 0:v -map 1:a -c copy`).
