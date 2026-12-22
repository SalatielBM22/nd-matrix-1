# Firmware unison is as loud as one voice: `--synth-unison-weights` was 3 dB hot at Unison 2 and 3

- **Checked:** 2026-12-22
- **Sources (local, never committed):** OS v1.66 ARM image and DSP images; factory program `Smooth Lead` with layer A set to PURE saw, filter off, vibrato off and Unison 0..3 (`ns4 convert --to-json` / `--to-ns4p`); `tools/arm_bulk_tables.py capture --eeprom` (ARM stores into the DSP data memory); `lle_engine_run --boot-log ... --synth-tap --volume 127 --note-on 1500:60:100 --ticks 48000`; `ns4 render-patch --note 60 --velocity 100 --frames 96000 --hold 96000`. Prior work: [synth-unison-level](synth-unison-level.md) (D178), [synth-p-writer](synth-p-writer.md) s4, [synth-rows-unison](synth-rows-unison.md) (D194).
- **Question:** the switch gives every unison voice a gain of 1.0. It moves programs by up to 6 dB and clips one. Which firmware factor does the native sum miss?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. ARM words after the program load (VERIFIED, run)

ORG core 2 (ORG core 1 and PNO core 2 get the same words), layer A, slot 0:

| Unison | `P[16]` (stage gain) | Weights osc 1 (`P[-16]`, `P[-14]`) | Weights osc 2 (`P[-12]`, `P[-10]`) | Ratios osc 1 (cents) | Ratios osc 2 (cents) |
|---:|---:|---|---|---|---|
| 0 | 0.25 | 1, 1 (lane pair) | 0, 0 | 0 | 0 |
| 1 | 0.25 | 0.92388, 0.38268 | 0, 0 | ±2 | 0 |
| 2 | 0.176777 | 0.92388, 0.38268 | 0.92388, 0.38268 | ±4 | ±1.32 |
| 3 | 0.176777 | 0.92388, 0.38268 | 0.92388, 0.38268 | ±6 | ±2 |

`0.176777 = 0.25 / sqrt(2)`. [synth-unison-level](synth-unison-level.md) s2 read the weights and took `P[16] = 0.25` for every setting, so it predicted +3 dB at Unison 2 and 3. The writer's delta rows for `a >= 2` ([data/synth-p-words.csv](data/synth-p-words.csv)) and the wave stage words ([wave-lle-p-words](wave-lle-p-words.md)) already hold 0.176777.

Power of one lane, uncorrelated oscillators: `P[16]^2 x (number of oscillators) x (0.92388^2 + 0.38268^2)` = 0.0625 at every setting. **Unison is loudness neutral in the firmware.**

## 2. Levels, LLE against native (RMS against Unison 0, dB)

| Unison | LLE (synth tap, 1.9 s) | Native default | Switch before | Switch after |
|---:|---:|---:|---:|---:|
| 0 | 0 (-38.33 dBFS) | 0 | 0 | 0 |
| 1 | +0.18 | -3.21 | -0.20 | -0.20 |
| 2 | -0.99 | -2.65 | +3.37 | +0.36 |
| 3 | +0.27 | -3.24 | +2.78 | -0.23 |

- The LLE values are one window of beating voices; the 0.25 s segments swing by several dB around the mean (EMPIRICAL). The tap stand-in carries no layer gain or FX ([lle-synth-voice-path](lle-synth-voice-path.md)), so only the ratios are compared.
- The native default divides the sum by `sqrt(N)` and pans it, which leaves a channel 3 dB under one voice at every setting.
- The old switch was right at Unison 1 and 3 dB hot at Unison 2 and 3.

## 3. Fix

`synth_tables::unison_voice_gain`: with the switch a partner voice has gain `sqrt(2 / N)` (1.0 for two voices, `1 / sqrt(2)` for four). The default is unchanged (`1 / sqrt(N)`, `render_hash` bit-identical).

The switch now covers the Analog and Wavetable modes only. The words above are oscillator stage words. For Samples no firmware word is known: the ARM message stream is the same for Unison 0..3 ([#1122](https://github.com/ymatrix1/nd-matrix-1/pull/1122) found this), so a Sample layer keeps the default sum. The old switch raised Sample layers too (up to +6 dB, `Mellotron Voices`).

The same pull request reads the same level words for FM (0.25 for two voices, 0.176777 for four) and applies the same gain to its FM copies.

## 4. Factory sweep

384 factory programs, notes 48 / 55 / 64 / 72 at velocity 100, 2 s, key release at 1.5 s, switch against default.

| Build | Programs changed | Over 1 dB | Median | Max | New clip |
|---|---:|---:|---:|---:|---|
| before | 47 | 28 | 1.57 dB | 6.02 dB | `Ice Pad` (12 samples) |
| after | 32 | 18 | 2.01 dB | 3.01 dB | `Ice Pad` (3 samples) |

`Ice Pad` peaks at 0.92 in the default render and has a Unison 2 or 3 SUPER, wavetable and SUPER layer. It also clips under `--synth-settled-rates` and `--synth-fw-adr-law`.

## 5. Clips (not run here)

The clips are on the owner's PC. From the D178 table, predicted only:

| Clip | Default RMS error | Switch before | Switch after (predicted) |
|---|---:|---:|---:|
| `synth_phat3` (Unison 1) | -3.86 dB | -0.86 | -0.86 (unchanged) |
| `synth_leaky` (Unison 3) | -4.64 dB | +1.05 | about -2 |
| `synth_crunch` (SHAPE triangle, Unison 1) | +2.55 dB | +5.36 | +5.36 (unchanged) |

`synth_leaky` reads worse than with the old switch. The old gain closed part of a level gap that the firmware does not put into unison; the rest of that clip's error is elsewhere (ASSUMED: the row or the filter).

## Implications

- `--synth-unison-weights` and `--synth-oracle` (which includes it) change at Unison 2 and 3: 3 dB quieter than before.
- The switch is ready for the 17-clip guard. It is not a default candidate on its own: the SHAPE triangle row is still hot (D140, D194).
- The D194 clip and census figures for the unison weights were measured with the old gain and need a rerun.

## Follow-ups

1. Run the 17-clip guard with `--synth-unison-weights` and `--synth-oracle`.
2. Unison for Samples: capture with a bound sample.
3. SUPER and MULTI change their lane weights with Unison and keep unit norm; the native stage oscillators ignore Unison there.
