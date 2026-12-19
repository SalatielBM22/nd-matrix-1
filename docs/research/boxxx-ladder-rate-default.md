# Ladder24 law: host-rate independence made the default; the exact pole and the remaining Boxxx gap

- **Checked:** 2026-12-18
- **Sources:** [boxxx-synth-level-decomposition](boxxx-synth-level-decomposition.md); `tools/synth_validate.py` (17 clips, variant `strip+st+tbl` = the engine default, hardware clips local only) with the new `--extra=<flag>`; `ns4 render-patch` of this branch (release, rustc 1.100.0); the ARM-verified layer level law D87. Numbers only: [data/ladder_rate_default.json](data/ladder_rate_default.json).
- **Question:** can the host-rate defect of the Ladder24 law (D336) be fixed in the default without worsening the 17-clip guard, why does `synth_leaky` get brighter with the exact pole, and what is left of the Boxxx kick gap?

Tags per `.agents/rules/provenance-in-code.md`.

## 1. Result

| # | Finding | Tag |
|---|---|---|
| 1 | **The exact pole fails the guard.** Mean score over the 17 clips (this run, absolute values differ from D336's 4.10 / 4.15, the delta matches): legacy stepping 3.485, default after this change 3.485, exact pole 3.525. `synth_leaky` 0.71 to 1.53, `synth_phat3` 2.67 to 2.54, `synth_80s` 1.35 to 1.35 (RMS +1.8 to +1.5). The 14 other clips are identical to two decimals. | EMPIRICAL |
| 2 | **`synth_leaky` is not a cutoff error.** With the exact pole its bands are sub -1.4, low -1.2, mid +0.3, presence +2.0, brilliance +2.6 dB (relative bands, emulator minus hardware). Lowering the row cutoff factor (`--synth-filter-law` 0.6 / 0.8 / 1.0): score 1.13 / 1.43 / 1.65, but `synth_80s` 3.58 / 2.30 / 1.70 (brilliance -12.4 dB at 0.6): the clips disagree about the cutoff, so it is not the lever. | EMPIRICAL |
| 3 | **The noise layer explains a third of it.** Noise row gain 0.4 / 0.2 / 0.1 (`--synth-p table:noise=g/0/1/0.5/1`): score 1.53 / 1.21 / 1.11, brilliance +2.6 / +1.4 / +1.1. The row was fitted at 0.4 on the defective cutoff (D83: "8 dB too loud at the idle 1.0"), but the ARM word for noise equals the saw's (`P[16] = 0.25`, VERIFIED, [synth-p-writer](synth-p-writer.md) s3), so lowering it has no firmware support. | EMPIRICAL (render), cause ASSUMED |
| 4 | **Nothing flag-shaped closes it.** Exact pole with `--synth-fw-resonance` (no change, resonance 0.04), `--synth-filter-gain` (RMS only), `--synth-fw-env-law` (1.68), `--synth-settled-rates`, `--synth-fw-filter`, `--synth-unison-weights` (1.20, RMS -6.7 to -0.9), noise 0.1 with unison weights (1.08), all stay above the default's 0.71. Sub and low stay at -1.4 / -1.2 in every variant, so the missing term lifts the low end relative to the highs: a filter envelope depth or decay (Leaky Stabs II: Ladder24 2500 Hz, envelope amount 0.74, filter decay 1210 ms, drive 0.33), not a static gain. | EMPIRICAL |
| 5 | **Rate independence can be separated from the level.** The exact pole times `48000 / 2F = 0.553` equals the 48 kHz render of D276, because the legacy stepping is a first order pole at `fs / 2F` of the firmware pole. Default after this change vs legacy stepping at 48 kHz: all 17 clip scores equal to 0.01, RMS equal. | EMPIRICAL |
| 6 | **Rate table** (784 Hz sine through an 800 Hz Ladder24, resonance 0, dB re 48 kHz): legacy stepping -2.29 (44.1 kHz) / 0 / +14.74 (96 kHz); default -0.00 / 0 / +0.01; exact pole -0.00 / 0 / +0.01. Pinned by `default_ladder_law_does_not_depend_on_the_host_sample_rate`. | EMPIRICAL (test) |

## 2. Change

- Default: `SynthLayer::fw_ladder_host_rate` true, pole scale `COMPAT_POLE_SCALE = 48000 / 2F` (EMPIRICAL, the cutoff D276 was accepted at). Opt-out `--legacy-synth-ladder-step`.
- Opt-in unchanged in name: `--synth-ladder-rate` = exact firmware pole (scale 1.0). It is the setting that moves Boxxx's kick to 36 Hz (hardware 41 Hz, D336).
- Decision D337; spec `synth-engine.md`.

## 3. The remaining Boxxx gap (about 8 dB on the kick peak, synth only)

| Candidate | Result |
|---|---|
| Layer level law, squared against linear (5.5 dB) | **Closed: not a candidate.** D87 ran the real handler `0xC011BB48` in the ARM harness (30 synth cases): the word sent to the SY is `(v / 127)^2`, VERIFIED, and the synth layers use the same law as the piano. The "open question" of the decomposition note is answered by D87. |
| Stage oscillators plus P row for a fundamental-only program (6 to 7 dB) | **Open, no firmware evidence.** The saw row is 0.4 (EMPIRICAL, fitted on open filters); a 35 Hz ladder ringing at resonance 0.85 is outside the fit. Changing it needs the recording below. |
| Exact pole (cutoff 36 against 19 Hz, +15.5 dB on the kick) | Available opt-in; blocked from the default by `synth_leaky` (finding 1 to 4). |

**Recording that settles it:** Boxxx layer A alone (B, C and the piano off, arpeggiator off), one key at a time (notes 36, 43, 48), panel level, cutoff and resonance written down, line out in dBFS, then the same with filter envelope amount 0; and Leaky Stabs II layer A alone (noise layer off) with one key and the filter decay at 1210 ms. The first gives the stage and P row level for a ringing low ladder, the second the filter envelope depth that `synth_leaky` needs.

## 4. Implications

1. The sample rate no longer changes the Ladder24 sound; 44.1 and 96 kHz hosts now play the same as 48 kHz.
2. The default stays 0.553 of the firmware pole by an explicit EMPIRICAL constant until `synth_leaky`'s second error is found; then `COMPAT_POLE_SCALE` goes to 1.0 and `--synth-ladder-rate` becomes a no-op.

## 5. Follow-ups

- Find the filter envelope law for `synth_leaky` (hardware clip with a held note, or the ARM filter-envelope words of Leaky Stabs II).
- The recording of section 3.

## 6. Why the stage path loses the kick (follow-up, same day)

Method: `Boxxx.ns4p` of the v1.66 backup, layers B, C off, layer A as stored; single note 43, velocity 100, `--frames 96000`; band RMS (4th order Butterworth, zero phase) of the mono mix in dBFS. Layer A is **PURE wave 6 (category 0), which is white noise in the stage path** (`PWave::Noise`, D83) and a saw in the legacy chain (`waveform: Saw`; the legacy chain ignores the wave id, so its "saw at 98 Hz" is not the same signal). Scripts: `C:/tmp/lr/lym.py`, `bxm.py`, `tb.py` (not committed).

| Render of layer A, note 43 | 20 to 120 Hz | peak | peak Hz |
|---|---|---|---|
| default (stages, P row, law at 0.553) | -58.4 | 0.012 | 22 |
| `--synth-ladder-rate` (exact pole) | -49.6 | 0.028 | 38 |
| ... plus `--synth-fw-env-law` / `--synth-fw-filter` | -41.8 / -43.8 | 0.053 / 0.047 | 38 / 40 |
| ... plus `--synth-fw-resonance`, `--firmware-all` | -49.6 / -48.9 | 0.028 / 0.030 | 38 |
| noise row gain 0.4 to 1.0 / 2.0 (exact pole) | -50.1 / -44.6 | 0.021 / 0.050 | 38 / 49 |
| `--no-synth-stages --synth-p off --synth-ladder-rate` | -36.4 | 0.103 | 50 |
| `--no-synth-stages --synth-p off --no-synth-ladder-law` | -25.5 | 0.294 | 37 |
| `--synth-chain legacy` | -25.9 | 0.275 | 34 |

Same layer with the wave set to the PURE saw (wave 2): default -55.6, exact pole -40.8, `--no-synth-ladder-law` -43.6, stages off with no law -25.5, legacy -25.9. So the waveform identity is not the cause: a stage saw is as quiet as the stage noise.

| Term | Size on the 20 to 120 Hz band | Tag |
|---|---|---|
| Ladder law cutoff at 0.553 of the firmware pole (default) against the exact pole | 8.8 dB (noise), 14.8 dB (saw) | EMPIRICAL |
| Exact pole and law against the old ladder (`--no-synth-ladder-law`) with stages off | 11 dB (-36.4 against -25.5) | EMPIRICAL |
| Stage oscillator plus P row against the legacy oscillator, old ladder | 18 dB (-43.6 against -25.5, saw) | EMPIRICAL |
| Stage oscillator plus P row, exact pole | 4.4 dB (-40.8 against -36.4, saw) | EMPIRICAL |

The stage saw is 16.5 dB under the legacy saw before any filter (peak 0.0626 against 0.42, voice 0.25 x stage constant 0.25 x row 0.4), and at a 35 Hz cutoff only the 98 Hz fundamental of note 43 passes, so the whole level difference of the oscillator reaches the band; a program with an open filter hides it because the clip score is a relative spectrum. No constant, DC or high-pass explains it: DC is 0.0001 to 0.0004 in every render and no `fw_sine_hp` is on this path (DC removal is not a term). The 17 clips show the same sign on levels: the stage chain sits 2 to 5 dB under the hardware in RMS on most Part A clips (`lead_smooth` -3.8, `filter_bank` -5.2, `synth_leaky` -7.1; `ladder_rate_default.json`), so a level correction of the oscillator row exists, but it is a per-wave fit that needs the hardware recording of s3 above.

**Noise through a low ladder cannot be the whole kick.** White noise of RMS 0.58 x 0.1 (row 0.4 x 0.25) through a section pole at 35 Hz carries about 0.058 x sqrt(5 Hz / 24 kHz) = 0.8 mRMS before the resonance gain and 0.278 layer gain: about -53 dBFS, which is what the render shows. A hardware kick at -9 dBFS peak needs the loop to self-oscillate and saturate (the firmware model self-oscillates above q 0.67, finding 15 of the decomposition note), and then its level is set by the shaper, not by the oscillator. In the emulator the exact pole rings at peak 0.03 only; whether the hardware loop reaches saturation at resonance 0.85 is the open question, and it is a ladder-stage question, not an oscillator one.

**Synth bus against the piano.** Layer A level 0.528 gives a layer gain of 0.278 (D87, VERIFIED); the same law is applied to the piano, so the bus is not a term (the full-mix numbers of s1 row 12: 20 to 120 Hz -29.4 against -20.0 with the real keys).

### 6.1 One metric for the treble claim

Full mix, 30 s, `zq_boxxx3`, `--confirmed-only` (absolute dBFS | relative to the total):

| Clip | total | 1.5 to 3 kHz | 3 to 8 kHz | 8 to 20 kHz |
|---|---|---|---|---|
| hardware | -16.0 | -39.8 / -23.7 | -46.9 / -30.8 | -46.4 / -30.4 |
| default | -24.6 | -51.2 / -26.6 | -64.0 / -39.4 | -54.6 / -29.9 |
| stages off, P off, no law | -22.6 | -51.5 / -28.8 | -64.6 / -42.0 | -73.6 / -51.0 |
| `--legacy-all` | -20.5 | -43.3 / -22.9 | -42.7 / -22.2 | -48.9 / -28.4 |

Both statements are right for different bands. The 1.5 to 8 kHz absolute level does not move between the default and stages off (-51.2 to -51.5 and -64.0 to -64.6; relative -2.2 and -2.6 dB because the total rises 2 dB); the loss is the air band, 19 dB absolute and 21 dB relative (8 to 20 kHz, -54.6 to -73.6), which comes from the stage oscillators. The gap score counts only the five bands below 8 kHz (air is excluded, `SCORE_BANDS`), so the 6.09 against 5.40 comes from the relative bands (sub, low, mid, presence, brilliance) of the stages-off render, not from air. I used absolute and relative band RMS of the same two wavs; use these.

### 6.2 Fix and the guard

No fix is made default. The three terms are: the exact pole (blocked by `synth_leaky`, s1), the stage oscillator row (needs the recording; changing it moves 14 clips whose scores were fitted on it), and whether the hardware ladder saturates at resonance 0.85 (no firmware number). Any one of them as a default fails the D22 bar with the data in hand: the exact pole raises the 17-clip mean (3.485 to 3.525), and the row and shaper terms have no evidence beyond one clip.

## 7. Loop saturation and gain on the single note (requested follow-up)

Layer A alone, note 43, velocity 100, one second, exact pole unless noted (20 to 120 Hz band, peak of the mono mix, spectral peak of the first second).

| Question | Measurement | Reading |
|---|---|---|
| Does the legacy kick come from a self-oscillating loop? | Legacy ladder (`--no-synth-stages --synth-p off --no-synth-ladder-law`), resonance 0.7 / 0.8 / 0.85 / 0.9 / 0.95 / 1.0: band -26.3 / -25.7 / -25.5 / -25.2 / -25.1 / -26.6, peak 0.295 to 0.293 | **No.** The legacy kick does not depend on resonance at all (a 98 Hz saw fundamental through a low pass); the owner's "legacy reproduces the hardware" is a level match by a different mechanism, not evidence of ring saturation. |
| Does the stage ladder self-oscillate at 0.85? | Stage ladder, exact pole, resonance 0.7 / 0.8 / 0.85 / 0.9 / 0.95 / 1.0: band -59.2 / -60.8 / -49.6 / -42.8 / -41.8 / -41.1, peak 0.009 / 0.009 / 0.028 / 0.055 / 0.059 / 0.060, ring 38 Hz | The loop starts ringing above 0.8 and **saturates at peak 0.06 (-24 dBFS) at resonance 1.0**; this is the shaper limit through the layer gain 0.278 and the voice constant 0.25. The loop and shaper are the bit-exact stage (1840 of 1840 oracle words), so saturation is already modelled: no missing nonlinearity. |
| Can any firmware-law flag lift it? | exact pole plus `--synth-fw-env-law` -41.8, `--synth-fw-filter` -43.8, `--synth-fw-resonance` -49.6 (identical), `--firmware-all` -48.9, `--synth-filter-gain` (+1.2 dB only) | None reaches -25 to -29. |
| How much input gain gives the hardware kick? | Noise row 0.4 times 1 / 2 / 4 / 16 / 64: band -50.1 / -44.6 / -39.0 / -29.3 / -28.7, peak 0.021 / 0.050 / 0.081 / 0.280 / 0.291 | Drive of about **x16 (+24 dB)** reaches the hardware level and saturates (0.28 peak, -29 dB band, ring 50 Hz). |
| Full mix `zq_boxxx3 --confirmed-only` (hw kick median -9.0, sub -20.5, total -16.0) | default -23.2 / -30.1 / -24.6; exact pole -23.2 / -29.9 / -24.6; plus fw-env-law -23.2 / -29.9 / -24.6; plus fw-env-law and filter gain -23.1 / -29.8 / -24.6; noise row x4 -22.4 / -29.6 / -24.5; **noise row x16 -13.6 / -27.1 / -23.4**; stages off, P off, no law -12.6 / -25.2 / -22.6 | Only a gain of x16 on the stage oscillator moves the kick, and it does so without touching presence (1.5 to 8 kHz -48.9 against -51.2). |

Ring frequency: the exact pole rings at 38 Hz (hardware 41 Hz, legacy 33 to 37 Hz); the pole position of knob 16 is 36 Hz, so the 3 Hz offset is within the resonance peak shift of a four-section loop and the filter envelope tail, and tuning it by hand would be fitting without evidence.

**The missing piece is gain, not loop saturation.** The oracle end-to-end data (`synth-e2e-oracle-vs-native.csv`, ORG core 2 stream against the native chain on 5 programs) already shows the native filter output 3.0 / 5.6 / 9.2 / 10.4 / 16.9 dB under the oracle (`12dB Sweep`, `80s Sci-Fi`, `Phat 3 Osc`, `Smooth Lead`, `Crunch Synth`; oscillator path 11 dB under on two of them), so a level term between the oscillator and the layer output that the relative clip score cannot see is missing, and it is larger on this program. The Part A clips are 2 to 5 dB under the hardware in RMS, so a global lift of +9 dB would overshoot them; the term must depend on the program (cutoff or wave). Which one is not decidable here: the oracle programs all have cutoffs of 147 Hz or more, none at 35 Hz.

**Decision.** Nothing is changed: a global gain fails the clip RMS bar, a Boxxx specific gain is a per clip fit (ASSUMED), and the loop is already the verified stage. The next step that can be executed without hardware is the ORG oracle run of Boxxx layer A itself (the stream of `tools/synth_e2e_oracle.py` on `Boxxx.ns4p`: oscillator path and filter out RMS against native), which gives the program's missing level term from firmware (VERIFIED if run); the hardware recording of s3 stays the second source.

## 8. ORG core 2 oracle of Boxxx layer A (firmware, VERIFIED run) and the premise of the kick

Method: `tools/arm_dsp_capture.py one` (ARM firmware v1.66 boots with the program, recall plus key 60 velocity 100), `tools/synth_e2e_oracle.py report` on that stream (ORG core 2 image in `sharc-sys`, tap of the stage record, null B stage for the oscillator path), `synth_e2e_native` for the same layer. The program is Boxxx with layer A arpeggiator off (with the arpeggiator on the capture holds no key 60 voice word). Records are before the layer level, pan and FX; one voice. Local only, derived numbers.

| Stage (RMS dBFS, steady part, oracle / native) | oracle | native default | native `--synth-fw-adr-law` | ... plus noise row 1.0 | ... plus exact pole |
|---|---|---|---|---|---|
| Oscillator path (peak) | -16.8 (0.25) | -53.4 (0.011) | -30.8 (0.05) | -22.8 (0.12) | -22.8 (0.12) |
| Filter out (peak) | -41.6 (0.030) | -80.2 (0.0004) | -38.1 (0.02) | -38.0 (0.02) | -37.0 (0.03) |
| Level delta native minus oracle, filter out | | -38.6 | +3.5 | +3.6 | +4.6 |

| Finding | Tag |
|---|---|
| The oracle oscillator is the noise stage at P[16] = 0.25: peak 0.25, so the native noise row 0.4 times the voice constant 0.25 (peak 0.1) is 8 dB under the firmware at full envelope. D83 fitted 0.4 on `synth_leaky` while the Ladder24 cutoff was 0.553 of the firmware pole (D336); it is not firmware-backed. | VERIFIED (oracle peak), cause of the 0.4 EMPIRICAL |
| The oracle amp envelope reaches the note-off at 0.4886, 0.5 s into a 340 ms decay record: the firmware decay stops at about 0.5, it does not fall to 0. This is the sustain 0.5 that `--synth-fw-adr-law` assumes (D210, ASSUMED); this run supports it (one program, three channels equal). The default (`LEGACY_TABLES`, sustain 0, D237) lets the note die, which is 22 dB of the 36.6 dB oscillator path gap here. | VERIFIED (one program) |
| With the firmware envelope the native filter out is within 3.6 dB of the oracle (+3.5 to +4.6): the Ladder24 stage and loop are not under-driven on this program. The native filter-out level is no longer the gap. | VERIFIED (oracle), EMPIRICAL (delta) |
| **The firmware layer A is quiet.** Oracle filter out is -41.6 dBFS RMS and peak 0.03 (-30.6 dBFS) before the layer gain 0.278 (-11 dB), i.e. a peak near -42 dBFS in the mix; ordinary synth programs read -10 to -23 dBFS RMS at this stage (`synth-e2e-oracle-vs-native.csv`). A -9 dBFS kick at 41 Hz cannot come from layer A as stored, under the real ladder, with one key. | VERIFIED (oracle) |
| In the emulator the synth adds nothing to the full-mix kick: with layer A only, or no synth at all, the full mix is identical (kick median -23.2 dBFS, 33 kicks, total -24.7); the 20 to 120 Hz content of the default mix is the electric piano. The confirmed keys are 36 to 47 (65 to 123 Hz) at the bottom, so the 41 Hz peak of the hardware is not a played note either. | EMPIRICAL |

**Reading.** Three independent routes (layer A alone with every flag, the full mix with the firmware envelope, and the ORG oracle) agree that Boxxx layer A, as stored in the factory backup and played with one key, does not make a -9 dBFS thump. The default native chain is 38.6 dB under the oracle on this program because of two correctable terms (the noise row and the envelope tail), not because of the ladder; correcting both lands within 4 dB of the firmware at the filter and still leaves the synth 30 dB under the hardware kick. What can differ on the hardware is the panel: the performer may have opened the cutoff or turned the resonance (the video shows the OLED program, not the knob positions), or the kick may be the arpeggiated retrigger of a patch changed live. The legacy chain's -12.6 dBFS "kick" is the 98 Hz fundamental of a saw through a 35 Hz low pass (it is independent of the resonance, section 7), a coincidence of level, not evidence of the hardware path.

**What this unlocks, as a separate decision.** The oracle supports two corrections that move many clips and therefore need their own D22 pass: the noise row 0.4 to 1.0 (this run) and the firmware amp envelope tail (`--synth-fw-adr-law`, oracle level at off 0.49). They are not made default here: the noise row was fitted on `synth_leaky` and the tail changes every held note (D237), and neither explains the hardware kick.

**What settles the kick.** A hardware recording with the panel photographed (cutoff, resonance, level, filter envelope of layer A in the OLED and the knob positions) while the kick plays; or the OLED screen of the same video segment at the moment of the kick. Without it the premise "layer A makes the kick" is contradicted by the firmware oracle.

## 9. What the video shows (frames at 366 to 390 s, `z0UQuhlwkWI`, 1080p, whole panel and both hands)

| Observation | Reading | Tag |
|---|---|---|
| Piano section ON (LED lit, electric, soft timbre), organ ON LED dark and its meters dark; synth section ON; OLED `A:28 Boxxx`, `Pure White Noise` (ANALOG, PURE, wave 7 in the 1-based display = wave 6) | section_enable 3 = piano + synth, as stored | EMPIRICAL (frame) |
| Synth KB HOLD and ARP RUN lit, arpeggiator on, three layer buttons on; LED bars of the layer faders A 8, B 9, C 8 LEDs, static over 4 s | the bars show the stored layer level (A 0.528, B 0.661, C 0.528 match 8, 9, 8 of 10), they are not signal meters; the panel filter knob shown is the selected layer's (high, about 7.9 kHz: layer C), so layer A's knobs are not on screen | EMPIRICAL |
| Hardware kick (`hw.wav`, 8 kicks after 10 s): per kick the 20 to 150 Hz ring falls **62 to 70 Hz, 48 Hz, 38 to 40 Hz** over 75 ms at -11 to -14 dB (50 ms RMS), then -27 dB at 100 ms, period 0.535 s | a falling resonant sweep (filter envelope closing on a ringing ladder), not a fixed-pitch note | EMPIRICAL |
| Emulator layer A, note 43, same analysis: legacy ladder 45 to 35 Hz, -14.8 / -17.5 / -24.0 dB; stage ladder with exact pole and firmware envelope law 45 / 37 / 35 Hz, -31.3 / -34.6 / -40.9 dB; with noise row x16 -17.5 / -20.7 | the shape and decay are right in the stage path; it sits 16 dB under the legacy one and about 20 dB under the hardware | EMPIRICAL |

So the video fixes the shape (falling 70 to 40 Hz thump, 75 ms) and the level (-8 dBFS peak in the mix), and does not give layer A's knob positions or an independent level source. The stage path reproduces the shape and misses 16 to 20 dB, the firmware oracle of the stored program gives -30.6 dBFS pre-layer peak (s8): the two disagree by about 30 dB, which no emulator term explains and which is what a recording of layer A alone would resolve.

## 10. Level calibration of the video itself (first minute and every other program)

The start of the video holds no panel or level information (title card, then A:11 NS4 Palette; the description lists names only), but its audio has a global gain against the emulator that the Boxxx gap analyses never removed. RMS delta emulator minus hardware of the 13 clips of [ref_video_z0uqu_results.json](data/ref_video_z0uqu_results.json), default engine, absolute dB:

| Group | Clips (dB) | Median |
|---|---|---|
| Piano (6) | Felt -11.1, White -6.2, Pearl -9.3, Midnight -7.0, Velvet -7.6, Shimmer -8.2 | **-7.8** |
| B3 (4) | -9.4, -7.6, -0.7, -6.0 | -6.8 |
| Vox | -6.8 | |
| All 11 non-synth clips | | **-7.6** (mean -7.3) |
| Dual Gates / Boxxx | -11.8 / **-15.7** | |

Programs whose engines match the hardware well (piano and B3 relative scores 1.5 to 3.6) are all 6 to 11 dB under the video, so the video is about **7.6 dB louder than the emulator for the same program** (line level and YouTube loudness processing, or velocity); it is not a Boxxx effect. The earlier Boxxx numbers shift by that amount (hardware level minus 7.6 dB, `zq_boxxx3`, `--confirmed-only`):

| Metric | hardware | hardware calibrated | default | `--legacy-all`-like (stages off, P off, no law) |
|---|---|---|---|---|
| total | -16.0 | -23.6 | -24.6 (-1.0) | -22.6 (+1.0) |
| 20 to 120 Hz | -20.5 | -28.1 | -30.1 (-2.0) | -25.2 (+2.9) |
| kick median | -9.0 | -16.6 | -23.2 (**-6.6**) | -12.6 (**+4.0**) |

So after the calibration the default is within 1 to 2 dB in total and sub level and **6.6 dB under on the kick**; the stages-off render that the owner liked is 4 dB too loud on the kick (it is louder in total only by 1 dB). The "30 dB under" of the first reports was 7.6 dB of video gain, plus the piano hiding the synth, plus about 7 dB of real kick gap. The firmware oracle comparison of s8 (layer A peak -30.6 dBFS before the layer gain) is also 7.6 dB less far from the video than stated (about 22 dB); it still does not reach the kick, so the stored layer A alone is not enough, but a remaining kick gap of 7 dB is within the range of the real velocities (the render uses a flat 100) and of the arpeggiator retriggers (`--confirmed-only` keeps 87 of 447 events).

**Implication.** Compare absolute levels of this video with a 7.6 dB offset or, better, with the same offset the piano clips show. A global gain is not an emulator change: the Part A video clips show the opposite sign (RMS delta -2 to -5 dB, most synth clips) and are scored on relative bands. The remaining kick gap is 7 dB, not 30, and the stages-off preference is partly a loudness preference.

### 10.1 The first program of the video (A:11 NS4 Palette, 4 to 28 s)

The first 1.5 s are the title card (close-up of the reverb panel: ON, type STAGE, dry/wet about 4.5, GLOBAL off: the reverb belongs to the program), the music starts at 0.5 s and no calibration tone or level reference exists. The first program is a good match (piano + synth, `emu_vs_hw.py --events-from`, default engine, one render): score **1.49**, bands sub -4.1, low -0.1, mid +1.6, presence +0.7, brilliance +0.9, **RMS delta -8.5 dB** (hardware -14.5 dBFS). A program that matches in shape is still 8.5 dB under the video, which confirms the global video offset of s10 (-7.6 median over 11 clips, -8.5 here): about 8 dB of every absolute comparison with this video is the recording chain, not the engine.

## 11. Second video (Part A, `_zksT69H30c`, 4K AV1 3840x2160, other performer): Boxxx at 730 to 802 s

The synth panel is readable in the 4K crops (frames at 731 to 798 s, `tools`-free ffmpeg crops, not committed). The audio is the same 20 to 150 Hz analysis as s9 on 730 to 745 s.

| Observation | Value | Tag |
|---|---|---|
| Panel, layer A selected (SYNTH A LED, OLED `White Noise`, ANALOG, MISC, wave 1) | Filter FREQ knob low (about 2 of 10), RES/FREQ about 5 to 6, ENV AMT about 6, filter on; **none of the filter knobs moves between 731 and 798 s** except for a hand crossing the OLED at 772 to 778 s (layer-level edit, `Level Synth A`) | EMPIRICAL (frames) |
| Kick, 28 hits in 730 to 745 s, period 0.54 s (same tempo) | falling ring **65 to 72 Hz, 47 Hz, 37 Hz** over 75 ms, then -39 dB at 100 ms | EMPIRICAL |
| Kick level (20 to 150 Hz, 10 ms RMS) | median **-16.6 dBFS** at total RMS -21.9 dBFS: kick is **+5.3 dB over the total**; sub band RMS -31.0 | EMPIRICAL |

Conclusions:

1. **The premise of s8 is closed.** The performer does not change layer A's panel: the live-knob hypothesis is rejected. The kick comes from the stored program, as the firmware oracle assumed, so the 22 dB gap between the oracle's layer A and the kick is real emulator-vs-oracle-vs-hardware disagreement, not a performance.
2. **Same kick in two independent recordings** (other performer, other camera, other loudness chain): the same 65 to 70 Hz, 47, 37 Hz sweep and the same 0.54 s period. The shape in s9 is therefore not an artefact of one take.
3. **Level independent of the video chain.** Kick over total is +5.3 dB here and +7.0 dB in z0UQu (-9.0 against -16.0), +1.4 dB in the default emulator render (-23.2 against -24.6). The chain-independent kick gap is **4 to 6 dB**, consistent with s10 (6.6 dB) and with the 8 dB video offset being the recording chain.
4. The firmware kick has a faster decay than the stage render (-39 dB at 100 ms here, -27 dB in z0UQu at the same time, emulator -41 dB at 100 ms): decay is not the issue, level is.

**What remains.** A 4 to 6 dB kick level gap on a stored program that the oracle says is quiet. The two oracle-backed corrections (noise row 1.0, `--synth-fw-adr-law` tail) raise the oracle match to within +3.5 dB and are the next candidates; they still need their own 17-clip guard pass.
