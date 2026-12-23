# Synth units' amp cabinet (routine `0x122B1D`)

- **Checked:** 2026-12-23
- **Sources (local, never committed):** OS v1.66 and v1.68 update files; FX core 1 flat SRAM image and boot script (`tools/arm_bulk_tables.py capture`); the Amp type captures of synth, organ and piano units (`tools/fx_clients.py --slot Amp --units <n> --types-only`). Tools: `tools/fx_synth_cabinet.py` (tests `tools/tests/test_fx_synth_cabinet.py`), `sharc-fx` with `--pre` and `--fir-accel`.
- **Question:** what does the cabinet the synth units install do, and does the native cabinet (measured on the organ unit) stand for it?

Tags follow `.agents/rules/provenance-in-code.md`. `F = 43,402.34375` Hz is the DSP frame rate.

## 1. Answer

No. The synth units run another routine, with other words, at `2F` ([fx-unit-rates](fx-unit-rates.md)). Per channel:

```
y[n] = sum_{k < 130} fir[k] x[n - k] + g * H(x)[n - d]
```

`H` is twelve biquads in series. There is no added latency and no cross feed. At the same frequency in Hz the synth cabinet is about **6 dB louder** than the organ and piano one (s3).

| Cabinet | Types | `d` (frames at `2F`) | Non-zero FIR words |
|---|---|---|---|
| Twin | 1, 2 | 114 | lags 0 to 113 |
| JC | 3, 4 | 114 | lags 0 to 113 |
| Small | 5, 6 | 121 | lags 0 to 122 |

`d = -c[-2] / 2`. The "second buffer" of [fx-type-map](fx-type-map.md) s10 is the same channel's own input `d` frames ago, not another signal. The routine computes lags 64 to 129 on the SHARC+ FIR0 accelerator (13-word TCBs, one ring shared by both FX cores) and the rest in software.

The same code is the organ unit's Leslie cabinet row (`0x1237F8`), with Leslie words. That row is ported in `fx/fw_leslie_callee.rs` and is not touched here.

## 2. Verification (VERIFIED)

```bash
python -I tools/fx_synth_cabinet.py verify target/FX/core1_sram.bin target/bulk/fx_core1.script target/amp_u0.csv
```

The routine runs with its real context, after the FX core 1 pass block of each pass, 400 calls of 4 frames. Error is the largest difference over the largest output sample.

| Types | Signal | Equation against oracle | Oracle against itself, input scaled by 3 |
|---|---|---|---|
| 1, 2 (Twin) | impulse / noise | -58.2 / -50.6 dB | -49.2 / -45.6 dB |
| 3, 4 (JC) | impulse / noise | -121.1 / -116.2 dB | -130.2 / -123.1 dB |
| 5, 6 (Small) | impulse / noise | -115.4 / -108.6 dB | -116.3 / -107.0 dB |

The Twin figures are the routine's own rounding: the oracle differs more from itself than the equation differs from it. The other channel stays exactly zero.

Words in the ARM image, against the type switch:

```bash
python -I tools/fx_synth_cabinet.py check target/amp_u0.csv target/fw_unpacked/bank0_CODE.bin
```

Bank (60 words), FIR head and gain are word equal for all six types. Synth unit 1 gets the same words at its own addresses. v1.68 holds them at other offsets (tables `+0x3A0`, gains `+0x54`), and the loader finds them by content hash and by the pointers beside the gains.

## 3. Level and shape against the organ and piano cabinet

```bash
python -I tools/fx_synth_cabinet.py compare target/amp_u0.csv
```

Synth over organ, dB at the same Hz:

| Hz | 60 | 100 | 250 | 500 | 1k | 2k | 3k | 4k | 6k | 8k | 10k | 12k | 15k |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| Twin | +1.4 | +2.2 | +6.0 | +5.7 | +6.4 | +5.1 | +5.8 | +5.6 | +5.9 | +6.6 | +1.2 | +5.8 | +10.0 |
| JC | +5.6 | +4.9 | +6.6 | +4.2 | +5.3 | +6.9 | +6.4 | +4.5 | +1.0 | +7.1 | +5.4 | +5.2 | +5.3 |
| Small | +2.0 | +3.1 | +6.1 | +6.1 | +6.3 | +5.2 | +6.0 | +6.5 | +5.6 | +5.8 | +5.8 | +6.0 | +6.1 |

The drive sections of the synth unit (its own words, at `2F`) give the organ sections' response at the same Hz within 0.4 dB for types 1 to 5, with the same drive scalars, so the 6 dB comes from the cabinet. Type 6 differs above 8 kHz (15 kHz: -20 against -28 dB). EMPIRICAL: computed from the captured words, not run in the oracle.

## 4. Into the engine (ASSUMED step)

The engine runs the amp stage at `F`. When the update file is read, the `2F` impulse response is band limited by a windowed sinc half band and every second sample kept, 400 taps, run by the existing convolver. How the firmware itself returns from `2F` to `F` is not traced, so the ideal band limit is ASSUMED.

| Band | Largest error against the `2F` response |
|---|---|
| 60 Hz to 12 kHz | 0.12 dB (JC) |
| 12 to 18 kHz | 0.4 dB, in a JC notch at 14.2 kHz that is 62 dB under the peak; 0.26 dB for Twin at 18 kHz |

Test: `fx::fw_synth_cab::tests::with_an_update_file_the_real_cabinets_keep_their_response_at_f` (runs when `NS4_WAVE_TABLES` is set).

## 5. What else was open in the task

| Item | State |
|---|---|
| JC and Small cabinets of the organ and piano units | Already ported and default on (`fx/fw_cabinet_taps.rs`, [fx-type-map](fx-type-map.md) s10) |
| Leslie processor `0x1256AD` and its cabinet calls | Already ported word for word (`fx/fw_leslie*.rs`, [fx-leslie](fx-leslie.md)) |
| Leslie ring advance between calls, feed, level | Open: hardware behaviour that no image states ([fx-leslie](fx-leslie.md)) |

## Implications

- `--fx-synth-cab` (`FirmwareFx::synth_cab`, opt-in) gives the synth layers this cabinet. It needs `NS4_WAVE_TABLES`. Default audio is unchanged.
- Turning it on by default would raise synth layers with an amp by about 6 dB, which needs guard numbers and the owner's approval (D22).
- The piano units install routine A (the organ and piano response stays ASSUMED equal there).

## Follow-ups

1. A recording of a synth layer with an amp, to confirm the level.
2. Whether a later stage of the synth unit takes the 6 dB back (the unit's output gain is not traced here).
3. The type 6 drive sections above 8 kHz.
4. The `2F` to `F` step in the firmware mix.
