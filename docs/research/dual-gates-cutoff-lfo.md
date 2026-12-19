# A:17 Dual Gates is dark because the default cutoff LFO depth is about 50 times too small

- **Checked:** 2026-12-18
- **Sources:** hardware clip 192 s for 10 s of the local `z0UQuhlwkWI.mkv` (never committed); `Program/Bank A/Dual Gates.ns4p` of `Nord Stage 4 Factory Restore RevK v1.66.ns4b`; `tools/emu_vs_hw.py --confirmed-only` (video-detected keys, 25 notes); `ns4 render-patch` of this branch (release); [ref-video-z0uqu](ref-video-z0uqu.md) s3, s4, s4.2; [synth-env-oracle-trace](synth-env-oracle-trace.md) s7; D207. Numbers: [data/dual_gates_cutoff_lfo.json](data/dual_gates_cutoff_lfo.json), specs [data/dual_gates_cutoff_lfo_segments.json](data/dual_gates_cutoff_lfo_segments.json).
- **Question:** why is the native render of A:17 Dual Gates much darker and quieter than the hardware (RMS -14 dB, 3 to 8 kHz -27 dB relative in [ref-video-z0uqu](ref-video-z0uqu.md) s3)?

## 1. Answer

**The cause is a law, not a code defect: the default engine moves the cutoff with the LFO as `cutoff * (1 + 0.8 * amount * lfo)`, the firmware as `128 * amount * lfo` semitones.** Dual Gates layers A and B have the filter LFO (SawDown, 1.3 and 4.8 Hz) on the cutoff with amount 0.37 and 0.31 and the cutoff at 131 and 156 Hz, with filter envelope amount 0. The default law swings 131 Hz between 92 and 169 Hz (+-29 %), so the Lp24 never opens and almost nothing above 1 kHz exists. The firmware law swings it by +-47 semitones (131 Hz up to about 2.0 kHz at the LFO peak), the opening sweep that makes the "gates". The opt-in `--synth-fw-env-law` (D207) is that law. Tags: law VERIFIED against the SHARC oracle (D207, 12 `lfo` rows within 0.01 semitone, ARM depth word); LFO output full scale 0.5 ASSUMED in D207, now EMPIRICAL on one clip (s3).

## 2. Measured (10 s clip, video-confirmed keys, emulator minus hardware)

| Variant | mid dB | presence dB | brilliance dB | RMS dB | score |
|---|---|---|---|---|---|
| default | -14.5 | -43.9 | -27.0 | -4.2 | 18.79 |
| **`--synth-fw-env-law`** | -3.2 | -6.5 | +5.0 | -1.9 | **3.62** |
| fw-env-law + `--synth-fw-filter` | -4.6 | -7.3 | -9.7 | -2.7 | 4.90 |
| LFO amount 0 (default law) | -15.3 | -44.3 | -27.2 | -4.0 | 19.30 |
| cutoff 20 kHz, filter bypassed | -5.2 | +5.2 | +26.8 | +1.8 | 8.37 |
| cutoff 2 kHz | -4.3 | +6.5 | +17.7 | +2.8 | 6.98 |
| `--synth-oracle` / `--firmware-fx` | -13.9 / -13.5 | -43.3 / -42.7 | -26.6 / -24.1 | -9.3 / -4.2 | 18.62 / 18.07 |
| FX off (default law) | -16.5 | -46.5 | -24.8 | +4.0 | 20.07 |

Reading: the LFO off equals default (the default LFO does nothing audible); with the firmware law the mid to brilliance bands fall within 6.5 dB and the level within 2 dB; an open filter overshoots brilliance by 27 dB, so the hardware is neither open nor closed but sweeping. The firmware-fx flag, the oracle flag and the FX chain do not move the tilt (FX off: -46.5 dB presence), so the program FX (chorus, delay, reverb) are not the cause.

## 3. Separating level from tilt, and the LFO scale

- **Level.** The "14 dB quieter" of [ref-video-z0uqu](ref-video-z0uqu.md) s3 was measured with Transkun notes (a piano transcriber on an arpeggiated synth). With the video-confirmed keys the default gap is -4.2 dB and the firmware law gives -1.9 dB: most of the level gap was the note source, the rest the closed filter.
- **Tilt.** All of it is the LFO depth law. No cutoff mapping, unison or SuperSaw voicing change is needed (bypassing the filter overshoots).
- **Scale of the LFO output.** Scaling the depth (`lfo_amount` x k) under the firmware law: x0.5 score 11.58, x0.75 6.17, x1 **3.62**, x1.5 5.48, x2 6.72 (presence -10.8 .. +4.3 dB). The assumed full scale 0.5 of D207 is the minimum of this scan: EMPIRICAL, one clip, one program.
- **Owner listening (2026-12-18).** The owner compared the hardware clip, the default render and the `--synth-fw-env-law` render and said the firmware-law render sounds much better (EMPIRICAL, one listener, one clip).
- **Rhythm.** The attack time is 113 ms on the hardware against 57.6 ms (firmware law) and 133.5 ms (default); the gate edges are still not compared sample for sample. Open.

## 4. Reach and Boxxx

A scan of the 384 factory programs (v1.66) finds 34 programs with a layer on a cutoff LFO with amount above 0.02 (43 layers). Most are 0.02 .. 0.25 triangle LFOs; the large ones are Dual Gates (0.37 / 0.31), `ScissorSplit Whl` layer A (1.0, Square, cutoff 52 Hz), `Analog Creature` B (0.71), `PineScape Synth` C (0.48), `B3 Praise Split` A (0.47, S&H) and `FM Cloud Whl` C (0.37). Those are the programs the law changes most.

Boxxx (A:28): `--synth-fw-env-law` raises the synth-only level from -30.5 to -25.6 dB and the sub band from -9.2 to +2.9 dB, but the full mix hardly moves (score 5.40 to 4.82, RMS equal). So it explains part of the kick bass, not the 30 dB synth gap of [boxxx-synth-level-decomposition](boxxx-synth-level-decomposition.md) (PR 944, which does not cover Dual Gates).

## 5. The Boxxx lead (stage oscillators, P row, ladder law) does not apply

PR 944 found for Boxxx that the default-on stage oscillator P row (`--no-synth-stages --synth-p off`) and the Ladder24 cutoff law cost about 30 dB on one low-cutoff note. Same flags on the Dual Gates clip (emulator minus hardware, `run_d_boxxx_lead_flags` in the data JSON):

| Variant | mid dB | presence dB | brilliance dB | RMS dB | score |
|---|---|---|---|---|---|
| default | -14.5 | -43.9 | -27.0 | -4.2 | 18.79 |
| `--no-synth-stages --synth-p off` | -29.2 | -46.6 | -26.9 | -19.5 | 21.38 |
| `--synth-p off` | -32.4 | -42.6 | -24.2 | -8.8 | 22.33 |
| `--no-synth-ladder-law` | identical to default (Lp24 is not a ladder) | | | | 18.79 |
| fw-env-law | -3.2 | -6.5 | +5.0 | -1.9 | 3.62 |
| fw-env-law + `--no-synth-stages --synth-p off` | -2.6 | -10.7 | -17.9 | -8.1 | 7.29 |
| fw-env-law + `--synth-p off` | -3.9 | -8.5 | -10.7 | -3.2 | 5.35 |

Turning the P row off makes Dual Gates quieter and no brighter, and it worsens the best variant (3.62 to 5.35 or 7.29), so the P row is correct here and is not the cause; the ladder law is not in the signal path. No default is changed, so the validated synth clips (`tools/synth_validate.py`) are unaffected. (`super_lp24_scale` and the type scales were not varied: with the firmware law on, the Lp24 SuperSaw already lands within 6.5 dB.)

## 6. Limits

One 10 s clip of one program, lossy mono video audio, keys from the fingertip detector (25 notes). The firmware law also changes the filter envelope (here amount 0), so the clip supports the LFO term only. `--synth-fw-env-law` stays opt-in (D22); D326 proposes the flip.

## Implications

1. A:17 Dual Gates is explained by D207's LFO term; it needs no new law.
2. The ASSUMED LFO output scale of D207 gains one clip of support; a second program with a large cutoff LFO (`ScissorSplit Whl`, `Analog Creature`) in a hardware recording would settle it.
3. The owner decides whether `--synth-fw-env-law` becomes the default (D326).

## Follow-ups

- Hardware clip of `ScissorSplit Whl` or `Analog Creature` for a second LFO scale point.
- A render of the 34 programs with and without the flag to list the audible change before a flip.
- Compare the Dual Gates gate edges (hardware sharper) and the attack time.
