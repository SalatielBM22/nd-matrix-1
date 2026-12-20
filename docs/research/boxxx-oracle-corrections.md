# Boxxx oracle corrections (white-noise row 1.0, envelope law) through the D22 guards: both fail, both stay opt-in

- **Checked:** 2026-12-18
- **Sources:** `main` at `45040d668` (binary built with `cargo +1.100.0`), `tools/synth_validate.py` (17 clips), `tools/emu_vs_hw.py` (Part A 4K video `_zksT69H30c`, 733 to 763 s), the z0UQu `zq_boxxx3` full mix, `program_sweep` over the 384 factory programs; numbers in [boxxx_oracle_corrections.json](data/boxxx_oracle_corrections.json). Parent evidence: [boxxx-ladder-rate-default.md](boxxx-ladder-rate-default.md) s8 (ORG oracle of Boxxx layer A) and s11 (second video).
- **Question:** the two corrections the oracle supports for Boxxx layer A (PURE white-noise row gain 1.0 instead of 0.4, and the oracle envelope law `--synth-fw-adr-law` with the 0.5 decay sustain) get the native filter output within +3.5 dB of the oracle. Do they pass the D22 guards, so they can be the default?

## 1. Short answer

| # | Finding | Tag |
|---|---|---|
| 1 | **Neither passes the 17-clip guard.** Mean score: default 3.407, noise row 3.461, envelope law 3.656, both 3.718 (lower is better). Noise row: `leaky_stabs` 0.69 to 1.60 (the clip the D22 row 0.4 was fitted on). Envelope law: `leaky_stabs` 0.69 to 1.64, `filter_bank` 3.00 to 3.42, `sweep_12db` 1.50 to 2.61, `sine_pluck` 7.86 to 9.04. Both: `leaky_stabs` 2.68. The bar (mean not worse, no clip worse by more than 0.3) fails for each variant | EMPIRICAL |
| 2 | **Neither moves the kick.** `zq_boxxx3` full mix, kick median -23.2 dB in all four renders (hardware -9.0), sub band -30.0 to -30.1 (hardware -20.5), total -24.5 to -24.6 (hardware -16.0). The 4K Part A clip: kick over total +0.8 (default), +2.4 (noise), -0.3 (envelope), -0.4 (both) against +4.4 on the hardware | EMPIRICAL |
| 3 | **They make the 4K Part A Boxxx clip worse.** Score 3.94 (default), 4.53, 4.55, 5.71 (both); brilliance +1.9, +7.1, +6.8, +12.7 dB (hardware 0); air +9.6 to +19.2 dB. The only thing that moves toward the hardware is the 1.5 to 8 kHz level of the full mix (-51.3 default, -46.3 both, hardware -39.5), which is the hat layers | EMPIRICAL |
| 4 | **384-program sweep.** Noise row alone: 6 programs move by more than 0.05 dB, one by more than 1 dB (`Singing Upright` +2.3), none by 3 dB. Envelope law alone: 246 programs move, 36 by more than 1 dB, 13 by more than 3 dB. Both: 246 / 38 / **14 programs move by more than 3 dB**. No NaN, no new peak above 0 dBFS in either mode | EMPIRICAL |
| 5 | **Decision: both stay opt-in** (`--synth-noise-row-oracle`, `--synth-fw-adr-law`), D335. Blockers: `leaky_stabs` for the noise row (the clip that sets 0.4), four clips for the envelope law | |

## 2. The 17-clip guard

Variant `strip+st+tbl` (the default path) of `synth_validate.py run` with `--p-table table:noise=1/0/1/0.5/1` and/or `--extra=--synth-fw-adr-law`. Score is the mean |band delta| over five relative bands, lower is better.

| Clip | default | noise 1.0 | envelope law | both |
|---|---|---|---|---|
| lead_smooth | 0.64 | 0.64 | 0.75 | |
| pad_silk | 1.69 | 1.69 | 1.82 | |
| leaky_stabs | 0.69 | **1.60** | **1.64** | **2.68** |
| filter_bank | 3.00 | 3.00 | **3.42** | **3.42** |
| sweep_12db | 1.50 | 1.50 | **2.61** | **2.61** |
| sine_pluck | 7.86 | 7.86 | **9.04** | **9.04** |
| other 11 clips | unchanged by the noise row; envelope law within 0.15 | | | |
| **mean (17)** | **3.407** | **3.461** | **3.656** | **3.718** |

Per-clip numbers of every variant are in the JSON. The noise row only acts on `leaky_stabs` (the one clip with a white-noise layer in the set), which is also why it was fitted there (D22: 1.0 sat 8 dB loud, RMS -7.1 dB at 0.4 is still under). The oracle says the stage output of the stored Boxxx layer A is the noise times `P[16] = 0.25`; that is a statement about the oscillator word, and the hardware clip says the layer after the filter and layer gain is quieter than 1.0 gives. The envelope law holds the decay at 0.5 and speeds the attack with velocity; the clips with a slow filter envelope (`sweep_12db`, `sine_pluck`) lose presence.

## 3. Boxxx clips

| Render | total | sub 20-120 Hz | kick median | kick over total | 1.5-8 kHz |
|---|---|---|---|---|---|
| hardware, `zq_boxxx3` (z0UQu) | -16.0 | -20.5 | -9.0 | +7.9 | -39.5 |
| default | -24.6 | -30.1 | -23.2 | +1.6 | -51.3 |
| noise row 1.0 | -24.6 | -30.0 | -23.2 | +1.7 | -50.7 |
| envelope law | -24.6 | -30.1 | -23.3 | +1.6 | -49.3 |
| both | -24.5 | -30.1 | -23.2 | +1.4 | -46.3 |

4K Part A clip (`emu_vs_hw`, other performer; Transkun notes are piano-model junk for the synth, so absolute levels are 12.7 dB under the hardware in every variant and only relative numbers count):

| Render | kick over total | sub | score | brilliance | air |
|---|---|---|---|---|---|
| hardware | +4.4 | -30.8 | | | |
| default | +0.8 | -50.3 | 3.94 | +1.9 | +9.6 |
| noise row 1.0 | +2.4 | -47.8 | 4.53 | +7.1 | +14.2 |
| envelope law | -0.3 | -50.9 | 4.55 | +6.8 | +14.8 |
| both | -0.4 | -50.7 | 5.71 | +12.7 | +19.2 |

The kick is not produced by layer A in the default render, so a layer A correction cannot lift it: layer A alone and no synth at all give the same full mix (parent note s8). The corrections add noise energy to the hat layers instead (brilliance and air rise), which the hardware does not show.

## 4. 384-program sweep

`program_sweep` (4 notes, velocity 100, 96,000 frames, default mode; `--synth-noise-row-oracle` and `--synth-fw-adr-law` are accepted by `sweep_flags.rs`). Largest movers with both corrections, RMS and spectral centroid (4 notes, `render-patch`):

| Program | RMS | centroid Hz |
|---|---|---|
| F `Circus Box` | +13.0 dB | 996 to 387 |
| C `Daft Lead` | +8.6 | 543 to 433 |
| D `Danceflr Peak MW` | +6.9 | 5141 to 5489 |
| F `ScissorSplit Whl` | -6.1 | 1109 to 1276 |
| D `Chip Bass` | +5.9 | 3967 to 4083 |
| F `90s Organ` | +5.1 | 495 to 934 (**+440**) |
| E `Pillow Fight` | -4.6 | 732 to 672 |
| E `J3 Split Special` | +3.8 | 1866 to 1335 (**-531**) |
| E `Widthh` | -3.8 | 4606 to 6489 (**+1883**) |
| F `Bell Strings` | +3.7 | 2018 to 1619 |
| C `J3 Warm 80s Brs` | +3.5 | 540 to 567 |
| F `Fresh Air Keys` | +3.2 | 489 to 473 |
| D `Rose Synth Piano` | +3.2 | 422 to 398 |
| E `Steam Piano` | +3.2 | 1010 to 1631 (**+620**) |

Three programs also move by more than 500 Hz in centroid (`Widthh`, `Steam Piano`, `J3 Split Special`) besides `Circus Box` (-609). The sweep has no centroid column: the centroid is measured on the 14 programs above only. Sample rate: `ns4 render-patch` and `program_sweep` run at 48 kHz only, so 44.1 and 96 kHz were not measured; the noise row is a constant and the envelope law steps the settled tables per pass, neither has a host-rate term, but that is ASSUMED, not checked.

## 5. Implications and follow-ups

- The oracle match of the oscillator and amp envelope of one program is not a level fit for the layer after filter and gain: the corrections are right for the stage, wrong for what the owner and the hardware clips hear. A fix needs the layer gain stage after the filter, not these two terms.
- Open for the 4 to 6 dB kick gap: a measurement of layer A alone on the hardware (solo the layer, record) or the ARM-side layer gain path for a synth layer between the filter output and the mix.
- The single-correction flags are kept for experiments: `--synth-noise-row-oracle` (new) and `--synth-fw-adr-law` (D210).
