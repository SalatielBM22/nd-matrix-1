# LLE Leslie / FIR0 and Amp To Rotary vs native `fx.rs` and `rotary.rs`

- **Checked:** 2026-12-20
- **Sources (local, never committed):** OS v1.66 `target/bulk/pno_core1.script` (via `C:/tmp/leslie_tail.bin`, `tools/fx_leslie_tail.py`), `crates/nord-tools/src/bin/leslie_amp_compare.rs` (new, reproducible on synthetic chord + impulse, no firmware bytes committed). Prior notes: [fx-leslie](fx-leslie.md), [b3-leslie-fir-accel](b3-leslie-fir-accel.md) (D304), [b3-leslie-fir-tail](b3-leslie-fir-tail.md) (D306), [b3-leslie-native-vs-lle](b3-leslie-native-vs-lle.md), [amp-types-789](amp-types-789.md) (D195), [leslie-settings](leslie-settings.md), [leslie-gate](leslie-gate.md) (D148), [fx-amp-types](data/fx-amp-types.csv).
- **Question:** Where do the rotary/Leslie and Amp models run in the SHARC/ARM firmware, how do the oracle-exact Leslie (`0x1256AD` + `0x1237F8` + 402-tap `FIR0`) and native `OrganLayer::process_external_rotary` / `LayerFxChain` (`ToRotary`, `Twin`, `JC`, `Small`) compare on the same held organ chord and impulse, and is an opt-in native correction warranted?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. Where rotary/Leslie and Amp run in the firmware

| Subsystem | Core / routine | Parameters & ARM/EDT writers | Tag |
|---|---|---|---|
| **Leslie / Rotary processor** | **PNO core 1** `0x1256AD..0x126366` (calls cabinet routine B `0x1237F8` at `0xB2F29` / `0xB2F2B`, contexts `0xE359E` left / `0xE31A6` right). Not present in static FX/ORG images (`tools/fx_code_presence.py`: 0.00 score, D135). | Speed words `0xB2F25` (rotor), `0xB2F26` (horn), `0xB2FA1` (`0.5748 * horn`), written by `0xC020D68C` as `int(hz * 8388607 / 11025) << 8` (nominal 44,100 Hz; physical = nominal x `F/44100 = 0.98418`: horn 0.7873 / 6.8892 Hz, rotor 0.7185 / 6.2987 Hz). Ramp: `0xC02090F4` periodic tick every 10 ms (240 ticks @ 24 kHz); System menu Low/Normal/High (`Edt_Sys_kLeslie{Horn,Rotor}{Speed,Acc}`, `0x91..0x94`) via `0xC0112AC0`. Drive: `Edt_OrgCom_kEffectsLeslieDrv` -> `v / 127` in `0xB2F2D/2E/31/32` (0 at boot). | VERIFIED (speeds, ramp, menu tables, addresses); `0xB2FA1` factor EMPIRICAL |
| **Leslie cabinet & FIR0** | **PNO core 1** `0x1237F8` (32 newest SW taps `0x967A6..` / `0x96970..` + `IIR * c[-30]`, `c[-30]` = 0.2016 L / 0.01375 R) + **SHARC+ FIR0** (`DM(0x310C3000)` `FIR0_CTL1`, 4 chained 13-word TCBs `0xE31E6..` / `0xE35DE..`: 370 HW taps `0x96634..` / `0x967FE..`, `WINDOW=16`, exact 402-tap convolution with 0 gap / 0 overlap). | Coefficients loaded by ARM at boot (absent from static SRAM image; extracted locally by `tools/fx_leslie_tail.py`). `DM(0xC00DC)` countdown re-bases every 8 passes. Mic gain/delay `c[-30]` / `c[-2]` (`-726` L / `-796` R) written once at boot by `0xC0204FA4` / `0xC0204DD8`. | VERIFIED (CCES ArchDef, listing, boot log, D304) |
| **FX Amp drive & tone stack** | **FX core 1 / 2** drive stage `0x1228CF` (organ unit L3, `kAmpTypeNew` 1..6: Twin/Twin II, JC/JC II, Small/Small II) + 3-band EQ (`fw_eq.rs`). Cabinet module `0xC0442A94` carries the FX-core copies of `0x1237F8` / `0x1236F8` / `0x1235AA` / `0x125371`. | `Edt_Effects_kAmpTypeNew` 1..6 sends 13 context words (`G1`, `G2` slope/offset, two biquad sections; `docs/research/data/fx-amp-types.csv`). `drive_ui / 127` sets `PHASE_TARGET`. EQ bass/mid/treble via `fw_eq.rs`. | VERIFIED (oracle goldens, `fw_amp_types.rs`) |
| **Amp type 7 ("To Rotary")** | Layer switch `0xC021D064` installs Leslie-family chain rows (`0x125371`, `0x121BBA`, `0x124E0B`, `0x125142` fs/4 Butterworth ROM table), no drive stage words (`type_for(ToRotary) == None`). | ARM recall of type 7 and type 0 writes identical PNO core 1 words (D148); no filter of its own. Whether hardware keeps engine drive/EQ active under type 7 is unconfirmed (`ASSUMED`). | VERIFIED (capture, D148/D195); drive/EQ under type 7 ASSUMED |

## 2. Identical-input comparison (held organ chord & impulse)

`NS4_LESLIE_TAIL=C:/tmp/leslie_tail.bin CARGO_TARGET_DIR=target/ci1100 cargo +1.100.0 run --release -p nord-tools --bin leslie_amp_compare`

Deterministic 4 s chord (C3+G3+C4+E4+G4, 12 `ASSUMED` tonewheel-like harmonics up to 24x, `CHORD_INPUT_NORM = 0.07` `ASSUMED`, `FS_DSP = 43,402.34375 Hz`, 1 s skip). Bands (dB, Hann DFT on mono mix): `sub` 20–100, `low` 100–400, `mid` 400–2k, `pres` 2k–8k, `bril` 8k–16k Hz. `amL` = `(p95 - p5) / (p95 + p5)` (95th/5th percentile envelope depth via `leslie_probe::am_depth`), `hzL` = strongest envelope peak in 0.3–18 Hz, `p2pL` = full envelope peak-to-peak `20 * log10(max / min)` dB.

| Case | RMS dB | Peak dB | Width | sub | low | mid | pres | bril | amL | hzL | p2pL |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| `dry_input` | -22.75 | -12.78 | 0.000 | -36.4 | -24.4 | -28.5 | -36.4 | -56.6 | 0.371 | 0.60 | 13.3 |
| `fw_adv_tail_stop` (402-tap) | -19.56 | -8.15 | 0.426 | -37.8 | -25.1 | -22.1 | -36.2 | -84.4 | 0.323 | 0.90 | 11.1 |
| `fw_adv_tail_slow` (402-tap) | -20.99 | -7.44 | 0.495 | -37.7 | -26.0 | -23.5 | -34.0 | -78.7 | 0.314 | 1.55 | 11.1 |
| `fw_adv_tail_fast` (402-tap) | -20.88 | -8.12 | 0.512 | -40.0 | -25.3 | -24.3 | -31.2 | -75.2 | 0.331 | 13.75 | 11.2 |
| `fw_adv_tail_fast_d05` (drive 0.5) | -20.15 | -7.35 | 0.472 | -36.2 | -22.3 | -25.6 | -31.7 | -58.8 | 0.354 | 6.55 | 12.0 |
| `fw_adv_notail_slow` (32-tap) | -26.24 | -13.35 | 0.486 | -42.2 | -27.1 | -32.8 | -36.7 | -93.7 | 0.305 | 1.45 | 10.4 |
| `fw_adv_notail_fast` (32-tap) | -26.36 | -12.51 | 0.507 | -42.5 | -28.5 | -33.1 | -34.9 | -81.2 | 0.316 | 13.75 | 10.7 |
| `fw_reset8_slow` (no FIR0) | -34.86 | -19.15 | 0.598 | -53.1 | -39.2 | -43.5 | -37.8 | -52.8 | 0.342 | 1.50 | 12.3 |
| `nat_rot_stop_norm` | -24.87 | -13.65 | 0.477 | -37.9 | -25.7 | -32.8 | -40.6 | -68.1 | 0.372 | 0.65 | 12.3 |
| `nat_rot_slow_norm` | -23.98 | -12.18 | 0.340 | -36.9 | -24.7 | -30.9 | -42.1 | -65.0 | 0.425 | 0.70 | 14.3 |
| `nat_rot_fast_norm` | -24.07 | -11.80 | 0.326 | -38.0 | -25.5 | -30.4 | -41.0 | -61.4 | 0.466 | 6.25 | 17.0 |
| `nat_rot_slow_close` | -24.53 | -13.04 | 0.380 | -37.0 | -25.0 | -32.6 | -43.1 | -62.6 | 0.453 | 0.75 | 15.7 |
| `nat_rot_fast_close` | -24.67 | -11.35 | 0.364 | -38.1 | -25.8 | -32.1 | -41.4 | -62.0 | 0.478 | 6.30 | 18.1 |
| `nat_rot_fast_d05` (drive 0.5) | -16.32 | -4.47 | 0.324 | -30.2 | -17.7 | -22.7 | -33.2 | -53.7 | 0.458 | 6.25 | 16.5 |
| `fx_to_rotary_d0` | -22.87 | -13.00 | 0.054 | -36.5 | -24.4 | -29.0 | -36.7 | -56.6 | 0.382 | 0.55 | 13.5 |
| `fx_to_rotary_d05` | -13.68 | -4.66 | 0.054 | -27.3 | -15.2 | -19.8 | -27.5 | -47.4 | 0.361 | 0.55 | 12.8 |
| `fx_twin_eng_d0` | -23.57 | -11.70 | 0.053 | -38.8 | -25.1 | -30.6 | -33.7 | -50.9 | 0.372 | 0.55 | 12.5 |
| `fx_twin_fw_d0` | -21.17 | -8.84 | 0.043 | -36.1 | -24.6 | -33.6 | -23.6 | -58.5 | 0.275 | 3.50 | 8.5 |
| `fx_twin_eng_d05` | -14.37 | -2.98 | 0.052 | -29.5 | -15.9 | -21.5 | -24.5 | -41.7 | 0.359 | 0.55 | 11.9 |
| `fx_twin_fw_d05` | -18.69 | -7.76 | 0.040 | -34.0 | -23.0 | -31.4 | -20.8 | -51.6 | 0.204 | 3.50 | 7.5 |
| `fx_jc_eng_d0` | -22.57 | -9.43 | 0.052 | -39.2 | -24.5 | -28.6 | -31.6 | -50.7 | 0.350 | 0.55 | 11.6 |
| `fx_jc_fw_d0` | -24.73 | -10.46 | 0.044 | -37.4 | -31.7 | -32.1 | -26.2 | -55.8 | 0.237 | 3.50 | 7.1 |
| `fx_small_eng_d0` | -22.75 | -8.14 | 0.057 | -47.0 | -24.9 | -26.8 | -38.4 | -77.0 | 0.386 | 0.60 | 13.7 |
| `fx_small_fw_d0` | -25.25 | -10.66 | 0.062 | -50.5 | -30.4 | -28.0 | -35.4 | -68.3 | 0.352 | 0.75 | 11.9 |

**Note on chord baseline:** `dry_input` already carries slow inter-partial beating (`amL = 0.371`, `hzL = 0.60`, `p2pL = 13.3 dB`); compare modulation peaks relative to that baseline.

### Per-band delta: `native_rotary` minus `fw_adv_tail` (dB)

| Speed | RMS | sub | low | mid | pres (2–8 kHz) | bril (8–16 kHz) |
|---|---:|---:|---:|---:|---:|---:|
| Slow | -2.98 | +0.76 | +1.37 | **-7.39** | **-8.06** | **+13.65** |
| Fast | -3.19 | +1.96 | -0.16 | **-6.10** | **-9.79** | **+13.74** |

### FIR0 impulse response (4096 samples, impulse at index 64)

| Case | Total E (dB) | sub | low | mid | pres | bril |
|---|---:|---:|---:|---:|---:|---:|
| `ir_fw_adv_tail` (402-tap FIR0) | -5.45 | -75.7 | -76.1 | -66.8 | -66.8 | -80.4 |
| `ir_fw_adv_notail` (32-tap SW) | -9.20 | -80.0 | -76.0 | -76.3 | -76.2 | -94.6 |
| `ir_fw_reset8` (8-pass sawtooth) | -12.73 | -86.3 | -77.2 | -80.3 | -80.8 | -95.6 |
| `ir_nat_rot_norm` (native rotary) | -8.93 | -96.8 | -90.7 | -86.4 | -80.6 | -81.1 |

## 3. Largest differences traced to firmware behaviour

| # | Difference | Firmware / native mechanism | Tag |
|---|---|---|---|
| 1 | Native rotary is **-8.1 / -9.8 dB** in presence (2–8 kHz) and **-7.4 / -6.1 dB** in mid vs `fw_adv_tail`, yet **+13.7 dB** brighter in brilliance (8–16 kHz) | The firmware Leslie runs a 402-tap measured cabinet FIR (`370` HW FIR0 + `32` SW taps) plus `c[-30] * IIR` that rolls off >8 kHz (`ir_fw_adv_tail`: -13.6 dB from pres to bril). The native rotary uses a 1-pole 800 Hz crossover (`crates/nord-core/src/organ/rotary.rs:89-92`) and Doppler delay + reflections with no cabinet low-pass (`crates/nord-core/src/organ/rotary.rs:152-194`; `ir_nat_rot_norm`: -0.5 dB from pres to bril). | measurement `EMPIRICAL`; cause `ASSUMED` (1-run chord/IR; native filter `ASSUMED`) |
| 2 | Removing the 370-tap FIR0 tail drops `fw_adv` by **-5.3 / -5.5 dB** RMS, **-9.3 dB** mid, **-15.0 dB** bril; `PASS_RESET8` drops RMS to **-34.9 dB** with **+25.9 dB** brilliance excess | Exact 402-tap split (`b3-leslie-fir-accel.md` s2): SW runs lags 0..31, FIR0 runs lags 32..401. Without FIR0 acceleration the 8-pass TCB re-base creates a sawtooth comb. | measurement `EMPIRICAL`; cause `ASSUMED` (split mechanics `VERIFIED` in D304) |
| 3 | Fast AM peak is **13.75 Hz** on `fw_adv_tail` vs **6.25 Hz** on native | The firmware 65-point rotor table produces a **2x horn-rate** lobe (front + back pass per revolution: `2 * 6.89 = 13.78 Hz`). Native uses a single `cos(phase)` beam factor (`crates/nord-core/src/organ/rotary.rs:186-190`, 1x horn rate). | measurement `EMPIRICAL`; cause `ASSUMED` |
| 4 | Rotary drive `0.5` boosts native by **+7.75 dB** RMS vs **+0.73 dB** on `fw_adv_tail` (which adds **+16.4 dB** brilliance harmonics) | Native `tanh((1 + 3d) x)` (`crates/nord-core/src/organ/rotary.rs:77-88`) has uncompensated small-signal gain (4x at `d=1`). Firmware drive (`0xB2F2D..32`) is a hard-knee saturator with minimal level shift. | measurement `EMPIRICAL`; cause `ASSUMED` |
| 5 | `fx_to_rotary_d05` jumps **+9.19 dB** despite `ToRotary` being a pass-through; engine `Twin` is **-10.1 dB** vs `fw_amp_stage` in presence (`-33.7 - (-23.6) = -10.1 dB`), and drive 0.5 adds **+9.20 dB** on engine `Twin` (`-14.37 - (-23.57)`) vs **+2.48 dB** on firmware `Twin` (`-18.69 - (-21.17)`), a **+6.72 dB** larger jump | `amp_eq.rs` still runs the uncompensated engine drive `(1 + 4d) x .tanh()` when `amp_cabinet == ToRotary` (`crates/nord-core/src/fx/amp_eq.rs:131-138`, because `type_for(ToRotary) == None`). Engine `Twin`/`JC`/`Small` biquads are `ASSUMED` voicings; `fw_amp_stage.rs` runs the oracle-verified `0x1228CF` drive stage. | measurement `EMPIRICAL`; cause `ASSUMED` (`ToRotary` drive/EQ `ASSUMED`) |
| 6 | Stereo width: `fw_adv_tail` **0.495 / 0.512** vs native **0.340 / 0.326** (normal mic) | Firmware uses two separate measured cabinet mics (`c[-30]` 0.2016 L / 0.01375 R, delays `-726` / `-796`). Native uses symmetric phase-offset Doppler delays plus fixed early reflections (`crates/nord-core/src/organ/rotary.rs:152-194`). | measurement `EMPIRICAL`; cause `ASSUMED` |

## 4. Decision on native correction (D356, proposed, renumber on merge)

**No engine code change.** The oracle-exact firmware Leslie (`--leslie firmware --leslie-ring advance`, D22/D63/D98) and its 370-tap `FIR0` tail (`NS4_LESLIE_TAIL`, D306) are already implemented as opt-in paths. Modifying `organ/rotary.rs` to mimic the 402-tap cabinet would be an ad-hoc `EMPIRICAL` fit, and the D22/D136 guard is still not met for flipping `--leslie firmware` to default (in `b3-leslie-fir-tail.md`, `B3Wheels + --leslie firmware + tail` still reads `-9.10 dB` mean RMS and `+5.18 dB` 2–8 kHz vs LLE `pno1`). Defaults and `render_hash` stay unchanged.

## Implications

- Native `organ/rotary.rs` is not the source of any ">2 kHz excess" vs the firmware Leslie — it is actually **8–10 dB quieter** in 2–8 kHz and only brighter above 8 kHz (where the hardware 402-tap FIR0 rolls off).
- The large `Twin`/`JC`/`Small` presence and drive deltas are the next FX-rack parity bottleneck once `ToRotary` / amp routing are exercised end-to-end in the LLE.

## Follow-ups

1. Runtime derivation (without boot capture) for the 2x370 `FIR0` tail coefficients so `NS4_LESLIE_TAIL` can run without a local file.
2. Verify on hardware/LLE whether `ToRotary` (amp type 7) applies `drive_amount` or 3-band EQ, and isolate the `0.054` width / `-0.12 dB` residual in `fx_to_rotary_d0`.
3. Evaluate `fx_amp_fw` (`--firmware-fx-ports amp`) on the Part A clips against the engine `Twin`/`JC`/`Small` biquads (`+10.1 dB` presence gap on `Twin`).
