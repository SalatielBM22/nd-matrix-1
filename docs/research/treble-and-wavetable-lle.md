# Treble excess per engine on current `main` vs LLE, and the wavetable firmware bank default

- **Checked:** 2026-12-08 (commit `044aff4e3`)
- **Sources (local, never committed):** `Nord Stage 4 Factory Restore RevK v1.66.ns4b`, `Update Nord Stage 4 OS v1.66.exe`, `NEW NORD STAGE 4 - PROGRAMAS PRESETS DEMO (PART A) [_zksT69H30c].webm`, `target/fw_unpacked`, `target/PNO/core{1,2}_sram.bin`, `target/oracle/smp.bin`, `target/bulk/boot_log.jsonl`. Tools: `program_rank` + `tools/rank_band_by_engine.py`, `tools/emu_vs_hw.py --confirmed-only`, `lle_engine_run`, `tools/arm_dsp_live.py --capture-tap`, `tools/lle_band_compare.py`, `ns4 render-patch`. No firmware bytes, sample data, or audio are committed.
- **Questions:**
  1. Does the common treble excess above 1.5–3 kHz stay gone on current `main` (after D215, D220, D276, D292), and what does the native engine's per-engine spectrum look like against the LLE?
  2. With evidence across the factory Wavetable programs (native placeholder vs firmware WAVE bank vs LLE), should D127 (firmware WAVE bank default when `NS4_WAVE_TABLES` is set) stay as-is, flip unconditionally, or be reverted?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. Short answer

| Item | Result | Tag |
|---|---|---|
| 384-program `program_rank` (native default vs `--firmware-all --firmware-routing`) | Non-organ groups agree within **0.13 dB** in 2–20 kHz (`piano+synth` `+0.05`, `synth` `+0.11`, `piano` `+0.07`, `organ+piano+synth` `+0.13`). `organ` moved from `-0.44` (D215) to **`-2.33` dB** (`4..8k` `+3.84`, `8..20k` `+8.56`) after D292 flipped the Vox default | VERIFIED (run, s2) |
| 6 Part A hardware clips (`emu_vs_hw.py`) | Common excess stays gone: `synth_lead` `+0.6` dB brilliance, `piano_dry` `+3.0` (replay velocity), `organ_b3` `-12.8` (confirmed-only; `+1.3` with D220 merged stream), `fx_amp` `+6.9`, `organ_vox` `+1.8 -> +3.1` (D292), `A:25` `+15.9` / air `+29.8` (D215/D221) | VERIFIED (run, s3) |
| Native default vs LLE per engine (`lle_band_compare.py`) | **B3** (`+30.2` dB 2–20 kHz: LLE lacks Leslie `0x1256AD`, D190), **Vox** (`+10.3` dB on `PNO1` lane), **Pipe** (`+1.1` dB on host), **Piano** (`+4.3` dB vs pre-chain `SMP0` ring), **Synth Analog** (`Smooth Lead`: `+4.8` dB, shape `2.4` dB on `PNO2` voice window) | EMPIRICAL (run, s4) |
| Wavetable default (`NS4_WAVE_TABLES`, D127) | **Keep D127 as-is (default only when `NS4_WAVE_TABLES` is set, `--no-synth-wave-bank` opts out); do not flip `FirmwareOptions::default()` and keep D127 `proposed`.** Zero clipping and zero silence on all 13 factory Wavetable programs, but vs `PNO2` LLE on the 6 sounding programs the firmware bank has mean third-octave shape error `12.5` dB vs placeholder `10.9` dB because P-block ratios/weights (`1, 1` / `0.5, 0.5`) are `ASSUMED` and no hardware WAVE clip exists (D22) | VERIFIED (safety) / EMPIRICAL (LLE, s5) |

## 2. Re-measurement: 384-program `program_rank` on current `main`

`program_rank <factory .ns4b> --note 60 --jobs 8` + `tools/rank_band_by_engine.py` (native default minus `--firmware-all --firmware-routing`, dB re total power):

| Engine group | n | 1–2 kHz | 2–4 kHz | 4–8 kHz | 8–20 kHz | 2–20 kHz mean (worst) | \|d\| > 1 dB |
|---|---|---|---|---|---|---|---|
| `piano+synth` | 173 | +0.20 | +0.10 | -0.58 | -0.62 | +0.05 (-11.87) | 31 |
| `synth` | 90 | +0.10 | +0.03 | -0.58 | -0.52 | +0.11 (+23.83) | 13 |
| `piano` | 77 | -0.04 | +0.07 | 0.00 | -0.23 | +0.07 (-2.26) | 9 |
| `organ+piano+synth` | 16 | +0.14 | +0.11 | -0.14 | -0.07 | +0.13 (-6.99) | 6 |
| `organ` | 12 | -3.75 | -2.59 | +3.84 | +8.56 | -2.33 (-14.88) | 7 |
| `organ+synth` | 10 | -0.37 | -3.36 | -2.42 | -1.68 | -3.28 (-16.63) | 5 |
| `organ+piano` | 6 | -2.28 | -3.64 | -7.77 | -6.88 | -3.28 (-20.55) | 1 |

## 3. Re-measurement: 6 Part A hardware clips (`emu_vs_hw.py --confirmed-only`)

Native default minus hardware recording (dB re RMS, `docs/research/data/emu_vs_hw_treble_excess.json`):

| Clip | Presence (1.5–3 kHz) | Brilliance (3–8 kHz) | Air (8–20 kHz) | Score | Notes |
|---|---|---|---|---|---|
| `organ_b3` | -10.0 | -12.8 | +17.4 | 5.45 | Confirmed-only note set; D220 merged stream gives brilliance `+1.3` |
| `organ_vox` | +0.8 | +3.1 | +3.5 | 2.89 | Moved from `+0.1 / +1.8` (D215) after D292 Vox default |
| `piano_dry` | +2.2 | +3.0 | +0.3 | 2.02 | Replay velocity 100 (`EMPIRICAL` clip velocity ~80–85) |
| `synth_lead` | -1.4 | +0.6 | +29.5 | 0.64 | Within 2 dB in presence and brilliance |
| `super_lp24_sidechain` (A:25) | +5.2 | +15.9 | +29.8 | 5.27 | Compressor-after-amp floor (D215) + SUPER LP24 factor 4.4 (D221) |
| `fx_amp` (Farfisa) | +2.1 | +6.9 | +8.3 | 3.23 | Source spectrum (D137 s4.2) |

## 4. Per-engine spectrum table vs LLE (`tools/lle_band_compare.py`)

Native `ns4 render-patch` default minus LLE (`lle_engine_run` host WAV at 43,402.34 Hz for B3/Pipe; `arm_dsp_live.py --capture-tap` `PNO1` lane for Vox, `PNO2` voice window `0xC1F89:8:1` at 86,804.69 Hz for Synth/Wavetable, `SMP0` ring `smp_tap.f32` for Piano; Sample `SY` stalls with `e = 0` and is excluded per `sy-pitch-e`). Band values are power-share differences in dB re total; `shape` is level-free third-octave mean |d| (100 Hz–8 kHz).

| Engine / program | LLE tap | 1–2 kHz | 2–4 kHz | 4–8 kHz | 8–20 kHz | 2–20 kHz share | Shape \|d\| (dB) | Caveat |
|---|---|---|---|---|---|---|---|---|
| Organ B3 (`B3 Old Forest`) | `lle_engine_run` host | +9.0 | +30.1 | +50.9 | +19.3 | +30.2 | 14.0 | LLE lacks Leslie `0x1256AD` (D190) |
| Organ Pipe (`Cathedral Pipes`) | `lle_engine_run` host | -9.1 | -2.3 | +15.7 | +15.7 | +1.1 | 7.7 | |
| Organ Vox (`Vintage Vox J3`) | `PNO1` lane (`2:0`) | -11.6 | +10.2 | +12.0 | -0.8 | +10.3 | 9.5 | `FX1` gates closed in LLE (`lle-amp-stage.md`) |
| Piano (`White Grand`) | `SMP0` ring (`smp_tap`) | +6.0 | +12.5 | +19.6 | -34.6 | +4.3 | 15.4 | Pre-chain layer A (53 ms) vs full native |
| Synth Analog (`Smooth Lead`) | `PNO2` `0xC1F89:8:1` | -1.2 | +4.8 | +6.2 | +4.4 | +4.8 | 2.4 | Pre-gain/pre-FX voice record vs full native |
| Synth Wavetable (6 programs, placeholder) | `PNO2` `0xC1F89:8:1` | -16.0..+9.7 | -8.3..+15.0 | -18.1..+4.9 | -54.2..+2.6 | -15.0..+13.3 | 10.9 mean | Pre-gain voice record; `PNO2` peaks +5.0 dBFS on `Shiny Synth Keys` (`ns4-8lfz`) |
| Synth Wavetable (6 programs, `NS4_WAVE_TABLES`) | `PNO2` `0xC1F89:8:1` | -3.5..+20.8 | -14.7..+20.3 | -34.9..+12.9 | -67.1..+4.5 | -15.9..+18.8 | 12.5 mean | Firmware WAVE tables with `ASSUMED` P-block (`1, 1` / `0.5, 0.5`) |

## 5. Wavetable firmware bank evaluation (13 factory programs)

`ns4 convert --to-json` across all 384 `.ns4p` files finds **13 programs (15 enabled layers)** with `osc_mode == "Wavetable"` (`program_sweep.json` counts 12 / 14). At key 60, velocity 100 (`ns4 render-patch --no-synth-wave-bank` vs `--synth-wave-tables <OS v1.66.exe>`):

- **Safety:** **0 clipped samples** and **0 silent programs** across all 13 programs (RMS `-34.9` to `-23.6` dBFS, peak `-19.3` to `-8.6` dBFS).
- **Placeholder vs firmware bank delta (native):** 4 programs have the Wavetable layer split/muted at key 60 (`dRMS = 0.0` dB). On the 9 audible programs, RMS moves `-2.0` to `+6.2` dB (`Broken Chip` `+6.2`, `Bell Strings` `+5.2`, `Gravity Whl` `+3.8`) and 2–20 kHz treble moves `-16.2` to `+4.0` dB (`Dreamy Syn Tines` `-16.2`, `Broken Chip` `-9.9`, `Gravity Whl` `+4.0`).
- **Against `PNO2` LLE (`0xC1F89:8:1`, 6 sounding programs):**

| Program | Placeholder `2–20k` diff (dB) | Firmware `2–20k` diff (dB) | Placeholder shape \|d\| (dB) | Firmware shape \|d\| (dB) |
|---|---|---|---|---|
| `Gravity Whl` | -15.0 | -4.1 | 18.5 | 20.8 |
| `Broken Chip` | +7.7 | -1.0 | 9.3 | 8.2 |
| `90s Organ` | -1.6 | -2.5 | 12.5 | 10.0 |
| `Bell Strings` | +11.7 | +1.5 | 10.6 | 14.2 |
| `Dreamy Syn Tines` | +0.2 | -15.9 | 6.8 | 14.5 |
| `Shiny Synth Keys` | +13.3 | +18.8 | 7.6 | 7.4 |
| **Mean (abs treble / shape)** | **8.3** | **7.3** | **10.9** | **12.5** |

## 6. Recommendation

- **Treble excess (row 23):** Keep closed as a "common excess"; the remaining per-engine differences against LLE/hardware are already tracked in their own items (B3 Leslie row 9, Vox residual row 25, A:25 LP24/compressor D215/D221, Farfisa source D137).
- **Wavetable default (row 20, D127):** **Keep D127 as-is (default on only when `NS4_WAVE_TABLES` is set, placeholder when unset, `--no-synth-wave-bank` opts out) and keep D127 `proposed`.** Enabling `NS4_WAVE_TABLES` is safe (0 clipping, 0 silence across all 13 programs) and improves 2–20 kHz treble on `Gravity Whl`, `Broken Chip`, and `Bell Strings`, but cannot be promoted to `accepted` under D22 yet because (1) the WAVE P-block ratios and weights (`1, 1` / `0.5, 0.5`) remain `ASSUMED` (worsening `Dreamy Syn Tines` and `Shiny Synth Keys` vs `PNO2` LLE), and (2) no hardware clip of a WAVE program exists.
