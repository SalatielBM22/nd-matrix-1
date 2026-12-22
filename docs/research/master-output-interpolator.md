# The master 4-section filter is a 2x interpolator, and the master bus output path

- **Checked:** 2026-12-22 (OS v1.66, FX core 1 image in `sharc-org`, `main` at the branch base)
- **Sources (local, never committed):** the FX image of the v1.66 update (`tools/ns4_dsp_images.py`, `tools/ns4_dsp_ldr.py --sram`). Read: [piano-receiver-scale](piano-receiver-scale.md), [lle-amp-stage](lle-amp-stage.md) addendum 4, [brightness-downstream-oracle](brightness-downstream-oracle.md) s3.1, [master-stage-clamp](master-stage-clamp.md), [fx-compressor-row](fx-compressor-row.md), [absolute-level-chain](absolute-level-chain.md).
- **Question:** what does the firmware do after the bus sum that the native master bus does not, and what should the native core port?

## 1. The filter interpolates by 2

`python tools/fx_input_path.py FX/core1_sram.bin interp` pokes the four SMP words and dumps the accumulator `0xC2862` (2 stereo frames a pass) and the filtered bus `0xC2872` (4 stereo frames a pass).

| Input per frame | Output, left channel, 4 frames | Model (zero stuffing, gain 2, four sections) |
|---|---|---|
| `+0.24959` constant | `0.24998 0.24919 0.24998 0.24919` | `0.24999 0.24919` |
| `+0.24959, -0.24959` | `0.10997 0.04626 -0.10997 -0.04626` | `0.10997 0.04626 -0.10997 -0.04626` |

VERIFIED: the model with `fw_coeffs::MASTER_IIR_WORDS` matches to 5 decimals (`fx::master_iir::tests::both_phases_match_the_oracle_output`). Holding the sample instead of stuffing a zero does not match.

This settles two earlier readings. The listing puts the filter in the output path (lle-amp-stage addendum 4), and the white-noise identity run sees no roll-off (brightness-downstream-oracle s3.1): both are right, because at twice the FX rate the filter is flat in band.

| Frequency | Firmware (sections at 2 x 43,402.34 Hz) | Native `master_iir_enabled` before (1x at 48 kHz) | Native now (2x of 48 kHz) |
|---|---:|---:|---:|
| 10 kHz | 0.00 dB | -0.19 | 0.00 |
| 12 kHz | 0.00 | -12.4 | 0.00 |
| 16 kHz | -0.01 | -56 | 0.00 |
| 18 kHz | -0.16 | -67 | -0.02 |
| 20 kHz | -2.7 | -57 | -0.2 |

Computed from the words. The 1x use was wrong: it was opt-in with no CLI flag, so no default render used it.

## 2. After the bus sum: firmware against native

| Stage | Firmware | Native default | `--firmware-master-stage` |
|---|---|---|---|
| Compressor on the summed bus | none: no gain computer between the sum and the DAC (VERIFIED, master-stage-clamp s6) | peak follower: `1 + 0.15 a` below 0.5, compression above, `a` = master compressor amount (ASSUMED) | none |
| Interpolation filter | 2x, section 1 | none | 2x of the host rate, one phase kept (ASSUMED) |
| Master word 0.1866 and volume | VERIFIED ([piano-receiver-scale](piano-receiver-scale.md)) | not applied: engine level is OQ20 | not applied |
| DAC one-pole 0.985 | not a DSP stage | applied (ASSUMED) | not applied |
| Clip | 0.999 (`0x3F7FBE77`) | 1.0 | 0.999, Main and Sub |

For a loaded `.ns4p` the master compressor amount is 0 (the file reader does not set it), so the default peak follower is already unity there; a new engine starts at 0.25 (+0.32 dB).

**Master compressor.** The Stage 4 firmware has compressor rows in the FX units, with a Global option, and no separate stage on the DAC bus. The engine's master amount is its own control. `--firmware-master-compressor` gives it the verified gain computer and row words instead of the peak follower (the follow-up of [fx-compressor-row](fx-compressor-row.md)). Position ASSUMED; 4 frames of latency.

**Master EQ.** Neither engine has one. The per-layer amp EQ is already the firmware port (D410).

## Implications

- The end of the piano path has no missing filter in the audio band: with the flag, levels change by the removed engine stages only.
- The absolute piano level (0.1866, the DAC x2) stays open (OQ20); nothing here moves it.
- A pass takes 2 input frames and gives 4 output frames on this path. This is an observation for OQ89 (opened by the FX routing work), not an answer.

## Follow-ups

1. The Sub bus has the same filter in the firmware (`0xC287A`); the native Sub pairs get the clip only.
2. A hardware clip above 16 kHz would be needed to tell the two interpolator phases or a true 86.8 kHz chain apart.
