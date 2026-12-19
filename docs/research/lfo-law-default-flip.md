# Default flip of the firmware cutoff LFO law (D326)

- **Checked:** 2026-12-18
- **Sources:** `tools/synth_validate.py` (17 clips: 11 Part A programs of `_zksT69H30c`, 6 Audible Genius lesson clips), `tools/emu_vs_hw.py --confirmed-only` over the 17 synth-related Part A segments of `emu_vs_hw_segments.json`, the A:17 Dual Gates clip of `z0UQuhlwkWI` (192 s, 10 s), `lfo_law_sweep` (new, `crates/nord-tools`) over the 384 factory programs of `Nord Stage 4 Factory Restore RevK v1.66.ns4b`; [dual-gates-cutoff-lfo](dual-gates-cutoff-lfo.md), [default-flip-audit](default-flip-audit.md), D207, D326. Numbers: [data/lfo_law_flip.json](data/lfo_law_flip.json). Clips and audio stay local.
- **Question:** is the firmware cutoff LFO law (`128 * amount * lfo` semitones, D207) safe and better as the default, and is the filter envelope half of `--synth-fw-env-law` needed for it?

## 1. Answer

**Flip the LFO term alone; keep the envelope law opt-in.** `--synth-fw-env-law` bundles two laws: the filter envelope depth (`2^(amount * 127 / 12 * level)` against `2^(amount * 8 * level)`) and the cutoff LFO (`2^(128 amount lfo / 12)` against `1 + 0.8 amount lfo`). The envelope half makes the validated clips worse; the LFO half does not touch any clip but improves three and fixes Dual Gates. New flag split: `SynthLayer::fw_lfo_law` (default on) and `fw_env_law` (opt-in, implies the LFO law). Opt-out: `--legacy-synth-lfo-law` (alias `--no-synth-fw-lfo-law`, also in `program_sweep`, and `--legacy-all`).

## 2. Synth validation set (17 clips, score = mean band gap to the hardware, lower is better)

| Variant | mean score | clips better | clips worse | over the D22 bar (3 dB presence / RMS) |
|---|---|---|---|---|
| old default (legacy LFO law) | 3.485 | | | |
| **LFO law only (new default)** | **3.407** | 2 | **0** | **0** |
| whole `--synth-fw-env-law` | 3.796 | 4 | 7 | 2 (`pad_silk` presence +1.1 to +7.3, `horizon_whl` -0.0 to +3.2) |

The task brief names a baseline of 4.10 (the 15-clip table of [synth-validation](synth-validation.md)); the default has moved since (D212, D223, D276, D321), so the baseline of this run is 3.485 with the same 17 clips and the binary of this branch with `--legacy-synth-lfo-law` equivalent. Changed clips (LFO law only against old default):

| Clip | old | new | presence dB old / new |
|---|---|---|---|
| `filter_bank` (A:75, BP LFO) | 4.30 | **3.00** | -6.4 / -2.0 |
| `leaky_stabs` | 0.71 | 0.69 | +0.9 / +0.8 |
| the other 15 | identical to 0.01 | | |

No clip moves by more than the 0.3 allowed; none worse. The envelope law makes `lead_smooth` 0.64 to 3.40, `pad_silk` 1.69 to 4.41, `horizon_whl` 1.43 to 3.19 (same pattern as [default-flip-audit](default-flip-audit.md) s2), so the bundle is rejected.

## 3. Other Part A segments (`emu_vs_hw_segments.json`, 17 synth, pad and organ segments)

Mean 2.666 (old) to **2.595** (LFO law). `synth_filterbank` 4.30 to 3.00 (presence +4.4 dB, brilliance -3.2 dB), `synth_leaky` 0.71 to 0.69, `organ_pipe` (Space Drama II, a synth layer under the pipes) **2.19 to 2.31**, the only worse segment (+0.12, brilliance -1.0 dB, level -0.03 dB). The other 14 are identical. The whole envelope law: mean 3.053.

## 4. A:17 Dual Gates (the motivating clip, 10 s of the second reference video)

| Variant | mid dB | presence dB | brilliance dB | RMS dB | score |
|---|---|---|---|---|---|
| `--legacy-synth-lfo-law` (old default) | -14.5 | -43.9 | -27.0 | -4.2 | 18.79 |
| **new default** | -3.2 | -6.5 | +5.0 | -1.9 | **3.62** |
| `--synth-fw-env-law` | -3.2 | -6.5 | +5.0 | -1.9 | 3.62 |

Identical: the filter envelope amount of Dual Gates is 0, so the LFO term is the whole effect (it was only an assumption in [dual-gates-cutoff-lfo](dual-gates-cutoff-lfo.md) s6).

## 5. 384 factory programs (`lfo_law_sweep`, 4 notes x 4 s, velocity 100, old default against new default)

- **NaN / Inf:** 0. **Newly silent:** 0. **Peak above 1.0 where it was not:** 0. Panics: 0.
- **Programs that change:** 32 (the others have no cutoff LFO above 0.02 or no synth layer sounding). 19 change by 0.1 dB RMS or less (24 by 0.5 dB or less).
- **Numerical guards** (`.agents/rules/dsp-and-realtime.md`): the cutoff is clamped to `14 Hz .. 0.48 fs` after the LFO term and capped at the `R` clip 1.99 inside `fw_lfo_cutoff_hz`; the full negative swing (-47 semitones) lands on the 14 Hz floor. No allocation was added to the render path (one `exp2` per sample in place of one multiply).
- Largest changes (RMS dB, centroid Hz old to new):

| Program | RMS dB | centroid Hz | note |
|---|---|---|---|
| Dramatic Opening | +10.9 | 134 to 281 | peak 0.07 to 0.19, quiet pad opens |
| Daft Lead | -4.1 | 730 to 508 | peak 0.14 to 0.10 |
| Dual Gates | +2.4 | 315 to 673 | the motivating program |
| Patch Fields | +1.1 | 363 to 320 | already clips (peak 1.00, 23 to 32 clipped samples of 384 000): not new |
| Time Warp Saw | +1.0 | 217 to 237 | |
| Filter Bank Ld | +0.9 | 733 to 382 | scores better on hardware |
| Strings and Saws, Analog Creature, Circus Box, PineScape Synth | +0.8 .. +0.3 | | |

Full list in `lfo_law_flip.json`. `Patch Fields` clips before and after (23 vs 32 samples): flagged, not caused by the flip; `Daft Lead` and `Dramatic Opening` are the programs to check by ear first. No hardware clip exists for them.

## 6. Why this passes D22

1. The law is `VERIFIED` against the oracle (D207: 12 `lfo` rows within 0.01 semitone, `tests` in `fw_cutoff_env.rs`); the output scale 0.5 is `ASSUMED` with `EMPIRICAL` support on one clip (Dual Gates depth scan minimum, [dual-gates-cutoff-lfo](dual-gates-cutoff-lfo.md) s3) and a second one here (`filter_bank`, better by 1.3).
2. Mean score better (3.485 to 3.407, 2.666 to 2.595), no validated clip worse by more than 0.3 (largest +0.12, `organ_pipe`), no clip over the 3 dB bar.
3. No program breaks (s5).

## Limits

Two hardware programs carry a cutoff LFO (Dual Gates, `filter_bank`); the other 30 changed programs have no hardware reference. `ScissorSplit Whl` (Square LFO, amount 1.0, cutoff 52 Hz) changes by only +0.02 dB RMS in the sweep and `B3 Praise Split` does not change at all (its synth layer is not sounding in the sweep notes or sits under the organ); both stay unchecked by ear. Rhythm and attack time of Dual Gates are still open ([dual-gates-cutoff-lfo](dual-gates-cutoff-lfo.md) s3).

## Implications

1. Cutoff LFO law default is the firmware law; legacy opt-out documented.
2. The filter envelope law stays opt-in (its own level link is `ASSUMED`).

## Follow-ups

- A second hardware program with a large cutoff LFO (`ScissorSplit Whl`, `Analog Creature`) for the output scale.
- Listen to `Dramatic Opening` and `Daft Lead` (largest level changes).
