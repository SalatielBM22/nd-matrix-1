# Host sample rate census (D329)

- **Checked:** 2026-12-18
- **Sources:** `crates/nord-tools/src/bin/fw_parity_sweep.rs` (`--variants none --rates 44100,96000 --velocity V`, release build, `cargo +1.100.0`), the 384 factory programs of the local `.reference` factory bank (never committed; every number below is a derived statistic, D20, D128), `fx/canon_rate.rs`, `fx/tests_canon_rate.rs`, [firmware-parity-audit](firmware-parity-audit.md) s5.
- **Question:** which stage makes the default render depend on the host sample rate, and does the render at 44.1 and 96 kHz agree with 48 kHz after the fix? The hardware has one rate, so an output whose meaning changes with the host rate is a defect and needs no hardware clip.

## 1. Method

Each program renders four notes (48, 55, 64, 72) held 2.08 s at velocity V, once at 48 kHz and once at 44.1 and 96 kHz (same seconds of audio, `ANALYSIS_SECONDS` of analysis). Per program: change of RMS (dB) and spectral centroid (Hz) against the 48 kHz render. Bands are `sub, low, mid, presence, brilliance, air`.

Attribution runs (`--base-flags "--legacy-X"`, 96 kHz, the 24 programs over the old criterion):

| Base | Programs still over (24 programs, 22 distinct slot labels in the comparison key) |
|---|---|
| default | 22 |
| `--legacy-arp`, `--legacy-morph`, `--legacy-routing`, `--legacy-synth-resonance`, `--legacy-synth-osc-env-morph`, `--legacy-lp24`, `--legacy-pump`, `--legacy-1khz-tick`, `--legacy-compressor-row` | 22 each (none moves a program) |
| `--legacy-synth-velocity` | 21 (Fresh Air Keys) |
| `--legacy-fx-rate` | 20 |
| `--legacy-mod2` | 13 |
| `--legacy-fx-ports` | 10 |
| `--legacy-all` | 4 |

Reading: the arpeggiator, morph, routing and envelope defaults are not the cause (the audit's guess for 8 programs came from `--legacy-all` also switching the synth strip). The cause is the per-layer FX chain: the Mod 1 and Mod 2 routines, the tone stack, the compressor, the delay and reverb all run **once per host frame** with coefficients, LFO steps and ring lengths written for one frame rate. Even the pre-D173 engine models (`--legacy-fx-ports`) keep 10 programs over, because they were tuned at 48 kHz too.

## 2. Fix (D329)

`LayerFxChain::new(fs)` builds the chain at `CANON_RATE_HZ` = 48 kHz and puts `CanonRate` (Blackman windowed sinc, 16 zero crossings per side, cut-off at the lower Nyquist, 256 phases) around `process_frame_with_bpm` when `fs` is not 48 kHz and between about 8 and 380 kHz. A 48 kHz host builds no converter, so its output is bit-identical (the golden `render_hash` segments are unchanged, see D329). Latency about 0.4 ms at every layer, bypassed or not. `LayerFxChain::new_native(fs)` builds the old per-host-frame chain for the oracle harnesses of `nord-tools` (`fx_cases`, `fx_parity`, `fx_live_native`, ...), which run at the firmware frame rate on purpose.

## 3. Census before and after

Rates against 48 kHz of the same build, four notes, all 384 factory programs, `fw_parity_sweep --variants none --rates 44100,96000 --velocity V` (before: the audit build at `ae0434a73`; after: this change).

| Build | Velocity | Host rate | Programs | Over (>3 dB or >500 Hz) | Flagged (>1 dB or >250 Hz) | Outside D329 tolerance (>0.5 dB or >100 Hz) | Median abs dRMS dB | Median abs dCentroid Hz |
|---|---|---|---|---|---|---|---|---|
| before | 100 | 44.1 kHz | 384 | 5 | 26 | 91 | 0.17 | 37 |
| before | 100 | 96 kHz | 384 | 24 | 145 | 221 | 0.58 | 22 |
| before | 40 | 44.1 kHz | 384 | 1 | 11 | 47 | 0.18 | 8 |
| before | 40 | 96 kHz | 384 | 25 | 151 | 223 | 0.61 | 21 |
| before | 127 | 44.1 kHz | 384 | 1 | 11 | 40 | 0.16 | 10 |
| before | 127 | 96 kHz | 384 | 26 | 137 | 217 | 0.55 | 23 |
| after | 100 | 44.1 kHz | 384 | 5 | 19 | 53 | 0.00 | 33 |
| after | 100 | 96 kHz | 384 | 6 | 14 | 37 | 0.01 | 1 |
| after | 40 | 44.1 kHz | 384 | 4 | 13 | 39 | 0.00 | 19 |
| after | 40 | 96 kHz | 384 | 8 | 19 | 40 | 0.01 | 1 |
| after | 127 | 44.1 kHz | 384 | 5 | 15 | 77 | 0.00 | 41 |
| after | 127 | 96 kHz | 384 | 6 | 13 | 34 | 0.01 | 1 |

Over the old criterion after the fix, per velocity (programs): velocity 100: 96 kHz Dramatic Opening, Danceflr Peak MW, Statement Syn Bs, J3 Soul Lead, Fresh Air Keys, ZigZag Arp J3; velocity 40: 96 kHz Dramatic Opening, Melody Pad, Statement Syn Bs, J3 Soul Lead, Patch Fields, Strings and Saws, ZigZag Arp J3, Forever Split; velocity 127: 96 kHz Dramatic Opening, Danceflr Peak MW, Statement Syn Bs, J3 Soul Lead, Fresh Air Keys, ZigZag Arp J3. At 44.1 kHz the 4 to 5 programs over are centroid-only moves with RMS within 0.7 dB (Supreme Soul Fp, Sidechain String, Modern Descender, Widthh, and Danceflr Peak MW at velocities 100 and 127). The acceptance target "every program within 0.5 dB and 100 Hz" is not met: 34 to 40 programs at 96 kHz and 39 to 77 at 44.1 kHz are outside it, all analog synth or sample layers (section 5); the FX chain contributes none that was found.


## 4. The 24 programs over the old criterion at 96 kHz (velocity 100)

| Program | Before dRMS dB | Before dCentroid Hz | After dRMS dB | After dCentroid Hz | Stage that followed the rate |
|---|---|---|---|---|---|
| A:18 Jazz Guitar II | +3.0 | +24 | +0.00 | +0 | FX chain stages (D329) |
| A:42 Bubbles Mk I | -6.2 | +233 | +0.00 | +0 | FX chain stages (D329) |
| A:48 Mega Line Whl | +3.3 | -195 | +0.04 | +14 | FX chain stages (D329) |
| A:52 Stereo Wah Clav | -4.2 | +157 | +0.03 | +3 | FX chain stages (D329) |
| A:62 Classic Wah Clav | -7.4 | +240 | -0.03 | -1 | FX chain stages (D329) |
| B:25 FM Cloud Whl | +3.6 | -114 | +0.00 | +6 | FX chain stages (D329) |
| C:12 Cool Vibe Mk I  | +4.1 | +21 | +0.00 | +0 | FX chain stages (D329) |
| C:18 Crackle n Pd Whl | -4.1 | +329 | -0.02 | +19 | FX chain stages (D329) |
| D:15 Arctic Choir Whl | +3.7 | -235 | +0.01 | +1 | FX chain stages (D329) |
| D:26 Dramatic Opening | +9.2 | +73 | +9.34 | +69 | Ladder24 law (D327, PR 948): clears with --legacy-synth-ladder-law |
| D:47 PWM and Noise | -3.8 | +124 | -0.03 | +4 | FX chain stages (D329) |
| D:58 Danceflr Peak MW | +3.9 | +3189 | +3.90 | +3359 | FX chain (fixed here); the firmware synth strip of its two Analog layers still moves (--synth-chain legacy clears it; open, follow-up bean) |
| E:14 Modern Descender | +1.1 | -667 | +0.19 | +107 | FX chain stages (D329) |
| E:15 Statement Syn Bs | +0.6 | +660 | +0.60 | +661 | Ladder24 law (D327, PR 948): clears with --legacy-synth-ladder-law |
| E:18 J3 Soul Lead | +10.7 | +21 | +9.81 | +27 | Ladder24 law (D327, PR 948): clears with --legacy-synth-ladder-law |
| E:27 Big White Scape | -3.8 | +33 | -1.24 | +17 | FX chain stages (D329) |
| E:38 PineScape Synth | -3.5 | +56 | +0.12 | +2 | FX chain stages (D329) |
| F:11 Silent Upright | +4.1 | -275 | -0.00 | -0 | FX chain stages (D329) |
| F:12 Long EP Ondre J | +4.7 | -20 | -0.01 | +0 | FX chain stages (D329) |
| F:14 Time Warp Saw | -3.2 | +11 | +0.00 | -0 | FX chain stages (D329) |
| F:42 Fresh Air Keys | +3.0 | -41 | +3.18 | -53 | Ladder24 law (D327, PR 948): clears with --legacy-synth-ladder-law |
| F:48 ZigZag Arp J3 | +3.9 | +206 | +3.78 | +205 | Ladder24 law (D327, PR 948): clears with --legacy-synth-ladder-law |
| F:53 EP Steps | +5.1 | +56 | -0.02 | -1 | FX chain stages (D329) |
| F:66 Vintage Strings | +0.4 | +571 | -0.02 | -7 | FX chain stages (D329) |

The programs that stay over are the Ladder24 law (D327 of PR 948: `--legacy-synth-ladder-law` clears five of the six, another session owns it) and Danceflr Peak MW, whose two Analog layers go through the firmware synth strip (`--synth-chain legacy` clears it, `--synth-p off` cuts it from 3.9 to 1.4 dB; the strip itself, not the FX chain, follows the rate there; open).

## 5. What is left inside the tolerance criterion (0.5 dB, 100 Hz)

- 44.1 kHz centroid moves of 100 to 550 Hz with RMS within 0.05 dB (Supreme Soul Fp, Texas Nights J3, Modern Descender, Widthh, ...): the largest band change is in the air band (the 20 kHz analysis limit and the 22.05 kHz Nyquist of the host cut the oscillator and sample content above it, which is resampling, not a defect) and the sample layers play the recorded samples at the host rate.
- 96 kHz: analog synth layers (oscillator content between 20 and 48 kHz that exists only at the higher rate: the `air` band moves by 15 to 27 dB for Statement Syn Bs, Classic Syn Bass, Analog Creature, ...) and the Ladder24 law.

## Implications

The FX chain no longer carries any host-rate dependence; the remaining differences are the Ladder24 law (PR 948), the firmware synth strip of Danceflr Peak MW and oscillator content above the 48 kHz Nyquist.

## Follow-ups

1. Danceflr Peak MW: bisect the firmware synth strip stage (P table words, `--synth-p off` moves it most).
2. After PR 948 merges, re-run the census (expect the five Ladder24 programs to clear).
3. Decide whether the canonical FX rate moves from 48 kHz to the firmware frame rate 43,402.34 Hz (one constant; changes every 48 kHz render, needs hardware evidence, D22).
