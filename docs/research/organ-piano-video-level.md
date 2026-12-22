# Organ against piano level inside one recording: the video cannot settle `K`; the default balance is within its error

- **Checked:** 2026-12-22
- **Sources (local, never committed):** DSoundman course video `zhdWGoWux1w` (Quick Start tutorial), 1:28 to 2:40; factory backup v1.66; `ns4` and `lle_golden` release builds of `origin/main` `c496ad23e`; [key_truth_v2.json](data/key_truth_v2.json) (window `v01_a`); Transkun 2.0.1 (piano notes, velocities, pedal). New tools: `tools/organ_piano_video_level.py`, `tools/organ_piano_video_metrics.py`. Numbers only: [spec](data/organ_piano_video_level.json), [results](data/organ_piano_video_level_results.json), [LLE rows](data/organ_piano_video_level_lle.json) (D20, D128). Screen values were read by eye from local frames (EMPIRICAL).
- **Question:** the organ against piano level is carried by `K = 2.8` (`EMPIRICAL`, OQ24). One recording plays both sections alone at known faders: what organ to piano ratio does it give, and does it move `K`?

No default, engine code or `render_hash` changed. No opt-in scale is added (s1, [D1183](../decisions/D1183-organ-piano-video-level-gives-no-scale.md)).

## 1. Short answer

| # | Finding | Tag |
|---|---|---|
| 1 | **Video organ/piano over native default organ/piano: -2.5 dB (Pearl Upright passage) and +0.9 dB (Bambino Upright passage)** at the transcribed velocities. Positive = native organ too quiet | EMPIRICAL (1 recording, 1 organ preset, 39 organ + 90 piano notes) |
| 2 | **Plausible range -4 to +6.5 dB** (piano velocity and block bootstrap, s4). 0 dB is inside it, so there is no correction to apply | EMPIRICAL |
| 3 | **The video cannot settle `K`.** It fixes only organ against piano, and the piano level has two candidates 16 dB apart. Against the native default piano `K` would be about 1.8 to 5.9; against `--firmware-piano-chain` the organ gain would be 0.31 to 0.45, under the verified 0.776 chain | EMPIRICAL |
| 4 | The "25 dB apart under one common path" of D49 is out of date: it predates the organ word 1.3 (D189) and the piano hold gain 0.21875 (D72). With both chains the native organ is now 7.9 / 4.8 dB too loud against the piano in this recording | EMPIRICAL |
| 5 | The organ truth labels match the audio: per-frame pitch match 0.69, against 0.45 one semitone off and 0.30 / 0.19 an octave down / up | EMPIRICAL (new control) |
| 6 | The LLE lane of this organ preset is 1.0 to 4.2 dB under the native default (neutral swell). The LLE cannot voice the piano | EMPIRICAL (3 keys) |

## 2. Already excluded by earlier work (not repeated here)

| Excluded or established | Where |
|---|---|
| No stored 2.8, 0.21875, `1/0.21875` or 0.357 word in the FX, PNO, ORG images or the ARM code; the FX mixer does not attenuate the piano | D85 |
| No organ lane gain in 96k logged ARM to DSP writes | D106 |
| The 13 dB per-engine spread is the replay stimulus, not band, sub, horn, silent frames, range or a level nonlinearity | D113 |
| Piano-to-Organ recall adds one word, 1.3; chain `1.6 x 1.3 x 0.3732 = 0.776`; no per-engine ARM gain | D189 |
| `K` is not applied in the FX unit; the 2D PNO blocks are summed at unity; the Reverb GLOBAL cell is not the missing gain | D39, D48, D49 |
| The LLE organ lane equals the verified chain without `K` (B3 -3.5 dB median, sd 6) | D315, [organ-level-lle-grid](organ-level-lle-grid.md) |
| Vox: the organ side equals the real lane (0.05 dB), the gap is downstream | D290 |
| Ten organ clips of two videos: default -3.3 dB, `chain` and `legacy` fail the guard; organ minus piano across clips +8.2 / -2.1 dB in the sign used here | D334 |
| FX core 2 and the gated Vox unit stage add nothing | [lle-amp-stage](lle-amp-stage.md), [vox-fxcore2-return](vox-fxcore2-return.md) |
| FX1 words (synth 0.8125, SMP 2.85) do not explain `K`; which bus the organ takes is open | D369, D475, OQ86 |
| The course organ and piano clips had been used for drawbar law and timbre, not for level | [dsoundman-course-organ-piano](dsoundman-course-organ-piano.md) |
| Truth labels are picture-only, one labeller; organ audio sounds an octave under the key | [video-key-detector](video-key-detector.md) s10 |

## 3. The two passages

| Item | Organ (window 119.2 to 128.0 s) | Piano (140.0 to 148.9 s, 149.4 to 159.4 s) |
|---|---|---|
| Program | A:11 with `B3 Gospel 1` (B3, C3 chorus, rotary slow, percussion off) | A:11 with `Hi-Fi Grand`, sample dialled to Pearl Upright L, then Bambino Upright M |
| Layer fader on the OLED | `Level Organ A 0.0 dB` (92 s) | `Level Piano A 0.0 dB` (72 s, 76 s) |
| Effects lit | Reverb only | Reverb only |
| Cables | stereo out and a sustain pedal; no swell or control pedal | same |
| Notes | 39 truth labels, releases from `key_ds/v01_a_edge.json` | 47 and 43 Transkun notes with velocity and pedal (median 57 and 63) |
| Controls | drawbars `[8,8,3,6,3,1,0,1,3]` from the LEDs; two neighbouring readings rendered too | Touch Heavy as stored |

Speech is outside every window.

## 4. Result

For each window the tool takes video minus native level (energy ratio, 40 Hz to 8 kHz). The unknown upload gain cancels in `error = delta(organ) - delta(piano)`.

| Level in the window, dBFS | Organ | Piano, Pearl | Piano, Bambino |
|---|---|---|---|
| Video | -17.1 | -19.1 | -21.5 |
| Native default | -21.3 | -25.8 | -24.8 |
| Video minus native (95 % block bootstrap) | +4.2 (+2.8 to +6.0) | +6.7 (+6.2 to +7.1) | +3.3 (+1.7 to +4.7) |

| Native organ | Native piano | Error, Pearl | Error, Bambino |
|---|---|---|---|
| default (`K = 2.8`) | default | **-2.5** | **+0.9** |
| `--legacy-b3` | default | -5.0 | -1.6 |
| `--organ-level legacy` | default | +6.2 | +9.6 |
| `--organ-level chain` | default | +8.2 | +11.7 |
| `--organ-level chain` | `--firmware-piano-chain` | -7.9 | -4.8 |

`--firmware-piano-chain` renders 16.2 and 16.4 dB under the default piano in these two windows.

### Piano velocity is the largest term

The organ ignores velocity; the piano does not. Transkun estimates velocity from sound, and the native piano then applies the stored Touch curve to it.

| Velocity change | -15 | -8 | 0 | +8 | +15 | +25 | Touch Medium |
|---|---|---|---|---|---|---|---|
| Error, Pearl | -6.6 | -4.7 | -2.5 | -0.6 | +1.2 | +3.7 | -1.0 |
| Error, Bambino | -3.2 | -1.2 | +0.9 | +2.7 | +4.3 | +6.5 | +2.3 |
| Spectral shape distance, Pearl (dB) | 3.17 | 2.24 | 1.64 | 1.09 | 1.45 | 2.72 | 1.11 |
| Spectral shape distance, Bambino (dB) | 2.22 | 1.82 | 1.45 | 1.13 | 1.44 | 1.95 | 1.02 |

The third-octave shape does not depend on level, so it is a weak independent bound: it favours 0 to +15 and is best at +8.

**Range.** Over offsets 0 to +15 the error is -2.5 to +1.2 dB (Pearl) and +0.9 to +4.3 dB (Bambino). The bootstrap intervals add about 1.7 and 2.2 dB (in quadrature with the organ's), giving -4 to +6.5 dB.

## 5. Confounders

| Confounder | State |
|---|---|
| Mix: gain set per segment or a limiter in the video edit | **Not excluded.** Crest factors give no sign of limiting (video 16.8 / 16.6 / 18.8 dB, native 15.6 / 15.5 / 19.6) |
| Layer faders | 0.0 dB read on the OLED for both |
| Master volume | knob not seen to move between the passages |
| Swell or control pedal | none plugged in; the native neutral swell is `ASSUMED` to be that state |
| Effects | Reverb on in both; removing it moves a level by at most 0.05 dB. Without the rotary the native organ is 1.6 dB quieter (it is on in the video); rotor phase is not matched |
| Organ labels | **no independent check of each note**; the pitch match (s1 finding 5) checks the set as a whole. Releases come from a detector |
| Organ drawbars | LED ladders partly hidden by handles; the two other readings move the organ by at most 0.25 dB |
| Piano notes, velocity | Transkun, one transcriber; s4 |
| Piano sample | two samples disagree by 3.4 dB |
| Sample size | one video, one organ preset, about 9 s per passage |
| OS version of the unit | not read; v1.66 `ASSUMED` |

## 6. LLE and the firmware stages

Organ preset of s3 through `tools/organ_level_census.py` (program FX off, one key, velocity 100, the boot swell of pedal 100 removed):

| Key | LLE lane over native `chain` | Native default over LLE lane |
|---|---|---|
| 48 | +10.1 dB | +1.0 dB |
| 60 | +6.8 dB | +4.2 dB |
| 72 | +8.9 dB | +2.1 dB |

This preset sits 7 to 10 dB above the verified chain, more than the B3 median of D315 (3.5 dB, sd 6).

`lle_golden` does not voice the piano (no SMP chip or sample library), so the LLE cannot render both.

The assembled firmware stages do not settle the ratio either. Arithmetic on the renders above, nothing rendered with these gains:

| Organ | Piano | Error, Pearl / Bambino |
|---|---|---|
| native `chain` | `--firmware-piano-chain` (FX1 unity) | -7.9 / -4.8 |
| native `chain` | chain plus the FX1 SMP words, +9.10 dB (D475) | +1.2 / +4.3 |
| same, organ through the synth FX1 words, -1.80 dB (bus open) | same | +3.0 / +6.1 |
| LLE lane (mean +8.6 dB over `chain`) | chain plus FX1 SMP words | -7.5 / -4.3 |

The second row needs no `K` and lands inside the video's range. It is a lead, not a result: the organ's FX1 bus is untraced (OQ86), the SMP reading with these words passes the DAC clip (D475), and the LLE lane moves it out again.

**Update 2026-12-22 ([organ-fx1-bus](organ-fx1-bus.md)):** the organ takes no FX1 word (unity), so the second row is the firmware pair and the third does not apply. It is now rendered (`chain-fx1` variants of the spec): +1.2 / +4.3 dB, as the arithmetic said. The SMP path does not pass the DAC clip. The LLE-lane row still holds, and in two more videos the organ of the firmware pair reads 6.7 and 0.1 dB under the hardware balance, so `K` stays.

## 7. Reproduce

`ns4` needs the OS update file and the factory bank configured (`ns4 firmware`, `ns4 library`).

```powershell
cargo +1.100.0 build --release -p nord-core --bin ns4
```

```powershell
uv run python -I -c "import sys; sys.path.insert(0,'tools'); import organ_piano_video_level as m; m.main()" --video VIDEO.webm --backup NS4B --ns4 target/release/ns4 --work WORK --out docs/research/data/organ_piano_video_level_results.json
```

```powershell
uv run python tools/organ_level_census.py --ns4 NS4 --lle LLE_GOLDEN --lle-dir LLE_DIR --base-eeprom LLE_DIR/arm/eeprom.bin --programs-root WORK --entry organ_v01a__default.ns4p --note 60 --work CENSUS --json out.json
```

The first run takes about 12 minutes (renders are serial). `WORK` holds vendor audio and renders and is never committed.

## Implications

- The default organ and piano balance stays. This recording gives no scale to ship, even as opt-in.
- `K` stays `EMPIRICAL`. A video cannot separate it from the piano level.
- A later change to either level can be checked here: the error in this recording should stay within about -4 to +6.5 dB. This is a same-recording check, tighter than the cross-clip balance of D334.

## Follow-ups

1. ~~Trace the organ's FX1 bus and the SMP path level (OQ86), render both, and re-run the tool.~~ Done: [organ-fx1-bus](organ-fx1-bus.md).
2. A hardware recording of one organ note and one piano note at a known velocity, fader and master volume decides the ratio directly.
3. A second video with both sections and labelled notes would test the 3.4 dB spread between the two piano passages.
