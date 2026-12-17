# B3 Leslie in the live PNO core 1 chain: SHARC+ FIR0 accelerator, ARM install gaps, and 26-organ census (OQ42)

- **Checked:** 2026-12-11
- **Sources (local, never committed):** `target/fw_unpacked/bank0_CODE.bin` (ARM, OS v1.66), `target/PNO/core1_sram.bin`, `target/bulk/pno_core1.script`, `C:/Analog Devices/CrossCore Embedded Studio 2.12.1/System/ArchDef/ADSP-21571-registers.xml` (symbol names and bit positions only), `Nord Stage 4 Factory Restore RevK v1.66.ns4b`, `NEW NORD STAGE 4 - PROGRAMAS PRESETS DEMO (PART A) [_zksT69H30c].webm`. Tools: `sharc-disasm`, `lle_golden`, `ns4 render-patch`, `tools/make_program_eeprom.py`, `tools/compare_core_lle.py`, `tools/dsp_lane_vs_hw.py`, `tools/emu_vs_hw.py`. Numbers and addresses only; no firmware bytes or audio committed (D20, D128). Builds on [b3-leslie-pump-install](b3-leslie-pump-install.md), [b3-leslie-lane-mixer](b3-leslie-lane-mixer.md), [b3-leslie-send-gains](b3-leslie-send-gains.md), [b3-leslie-native-vs-lle](b3-leslie-native-vs-lle.md), [lle-fx-stage-install](lle-fx-stage-install.md), and [audio-remaining](audio-remaining.md) row 9.
- **Questions:**
  1. Why do both the live LLE PNO1 Leslie chain (`0x1256AD`) and native `--leslie firmware --leslie-ring firmware` (`PASS_RESET8`) overshoot presence/brilliance by ~25 dB, and what actually sits behind `DM(0x310C3000)`?
  2. Which ARM functions allocate the stage pool slots at boot, send the pass-211 rotary routing batch, and why did `fx1` show `last-pass=106` / silence in [b3-leslie-send-gains](b3-leslie-send-gains.md)?
  3. How does the faithful LLE PNO1 Leslie chain compare with the Part A `organ_b3` hardware clip and with native `ns4 render-patch` (`default`, `B3Wheels`, `--leslie firmware`) across the 26 `pno1` organ programs of [chain-tap-census](chain-tap-census.md)?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. Short answer

| # | Finding | Tag |
|---|---|---|
| 1 | **`DM(0x310C3000)` is the ADSP-2157x SHARC+ FIR0 Accelerator (`FIR0_CTL1`), not a memcpy ring DMA.** `0xE31E6..0xE31FF` and `0xE35DE..0xE35F7` are 4 chained 13-word FIR TCBs (Right L/R, Left L/R; `FIR0_CHNPTR = 0x310C3070` set at `0x12105E` to `0x0A0E31F2`). Every 8th pass (`0x12112C`) writes `0x7` (`EN \| CH=3`, `DMAEN=0`), reads `INIDX`/`OIFIR` save-back (`0xE31F1/ED`, `0xE35E9/E5`) into `c[-10]/c[-8]`, and writes `0x107` (`DMAEN=1`) to run `WINDOW=16` outputs over `TAPLEN=370` taps (`0x96634..0x967A5` right, `0x967FE..0x9696F` left). `0x1237F8` computes the newest 32 taps (`0x967A6..`, `0x96970..`) and adds `c[-8] - 32` (the 370-tap tail from 8 passes earlier): exact 402-tap convolution with 0 gap and 0 overlap. The old `RingDma` (D126) misread TCB words `[2..5]` as a copy of coefficients into the audio output buffer (causing D172's +39.7 dB instability) | VERIFIED (CCES ArchDef, `sharc-disasm`, IR stats) |
| 2 | **Opt-in `FirAccel` (`core::periph::fir_accel`, `sharc-sys --fir-accel`, `NS4_LLE_FIR_ACCEL=1`) eliminates the +25 dB 8-pass sawtooth and restores the 370-tap cabinet tail.** On `B3 Chords n Solo` (rotary ON), `pno1` held RMS rises from `-36.11` (sawtooth) / `-29.58` (dry) to **`-23.40` dB DAC**, `p2-8` drops from `-2.8` to **`-51.4` dB**, `br3-8` from `-12.1` to **`-56.5` dB**. Against Part A `organ_b3` (`dsp_lane_vs_hw.py`), centroid is **`244.1 Hz`** (hw `338.2`), brilliance **`+0.7` dB**, and stereo width **`0.277`** (hw `0.271`, vs `1.000` dry and `0.776` sawtooth). On `B3 Old Forest` (rotary OFF), `FX_INSTALL` + `FIR_ACCEL` is **byte-identical** (`host hash=48f5a0a7548651ed`, `pno1 hash=a544a58cf9d1c52f`) to `FX_INSTALL` alone | VERIFIED (run, `NS4_LLE_DM_DUMP`, `dsp_lane_vs_hw.py`) |
| 3 | **ARM pool-slot boot skip, pass-211 routing setter, and `fx1` pass-106 explained.** (a) Pump constructor `0xC0227D60..0xC0228244` reads DSP slot counts via `0xC0066E64` at `0xC02281BC` from `0xC0546F28` (`[w1+4]` = `FX1`: `5,2,...`; `FX2`: `5,...`; `PNO1`: `7,7,3,1 = 18` slots, `0xC2F49/83/BD/D7`); `nord-arm/src/machine/boot.rs:92` hooks `spi_count_check` (`0xC02281F0`) with `Hook::ZeroR5`, skipping all `0x14`-byte slot pool allocations at boot. (b) Pass-211 10-word rotary routing batch (`b3-leslie-routing-batch.csv`) is sent at tick 234 by **`0xC0230CC8`** (ptr `0xC024A634`, PCs `0xC02316B0/1728/1890/190C` + `0xC001FFA0`). (c) `fx1` did not halt at pass 106: `B3 Chords n Solo` disables all organ layer FX (`mod1/2/amp/comp/delay/reverb` = false), so no post-106 FX messages are sent; with `CORE_ALIAS=pno1:pno2` + `STRIP_TX=pno2:c0000:fx1:2`, `fx1` runs all 16,276 frames and drives the host (`peak=0x3c81c864`) | VERIFIED (Unicorn trace, SRAM dump, `lle_golden` run) |
| 4 | **26-organ-program census vs working LLE `pno1` (`NS4_LLE_FX_INSTALL=1000,25` + `NS4_LLE_FIR_ACCEL=1`).** Across all 16 B3 programs (`16/16` succeeded), native `default` RMS is within **`+0.52` dB mean (`-1.35` dB median)** of `LLE pno1` DAC, whereas `B3Wheels` sits at **`-8.80` dB mean** (missing `K=2.8`) and `B3Wheels + --leslie firmware --leslie-ring advance` sits at **`-13.23` dB mean** and overshoots `2–8 kHz` by **`+8.44` dB mean** (`1.5–3 kHz` `+6.78` dB) because native `--leslie firmware` runs only the 32-tap SW FIR without the 370-tap HW FIR0 tail. 4 Vox and 2 Farfisa programs succeeded (`Vox` default within `-2.84` dB RMS / `-0.56` dB presence); 3 Vox + 1 Pipe2 hit `pno1` per-pass step limit (`7183..9944` steps) when all 18 PNO1 slots were active | EMPIRICAL (26-program batch, single note C4 vel 100) |

## 2. SHARC+ FIR0 accelerator mechanics and exact 402-tap alignment

From CCES 2.12.1 `ADSP-21571-registers.xml` and `sharc-disasm` of `PNO/core1_sram.bin` (`0x12105B..0x12105E`, `0x12112C..0x1211A8`, `0x1237F8..0x12390E`):

- **Registers:** `FIR0_CTL1 = 0x310C_3000` (`EN` bit 0, `CH` bits 1..=5, `DMAEN` bit 8), `FIR0_DMASTAT = 0x310C_3004` (`ACDONE` bit 6), `FIR0_CHNPTR = 0x310C_3070`.
- **Init (`0x12105E`):** writes `DM(0x310C3070) = 0x0A0E31F2` (top word `FIR0_CTL2` of Ch0 TCB `0xE31E6..0xE31F2`).
- **4 chained 13-word TCBs** (`0xE31E6..0xE31F2`, `0xE31F3..0xE31FF`, `0xE35DE..0xE35EA`, `0xE35EB..0xE35F7` looping back to `0x0A0E31F2`):
  - `CFIR = 0x172` (370 taps: `0x96634..0x967A5` right, `0x967FE..0x9696F` left), `CMFIR = 1`.
  - `IBFIR = 0x0A0E2E08 / 0x0A0E3200`, `ILFIR = 0x32A` (810 words = 405 stereo interleaved samples), `IMFIR = 2`.
  - `OBFIR = 0x0A0E31A6 / 0x0A0E359E`, `OLFIR = 0x40` (64 words = 32 stereo interleaved samples), `OMFIR = 2`.
  - `FIR0_CTL2 = 0x0003C171` -> `TAPLEN = 0x171` (370 taps) and `WINDOW = 0xF` (16 output samples = 8 passes x 2 frames/pass).
- **402-tap IR summary (`pno_core1.script`, no bytes dumped):** coefficients are stored oldest-to-newest (`h[401]` at index 0 .. `h[0]` at index 401):
  - Right (`0x96634..0x967C5`): 398/402 nonzero, peak at index 380 (`-0.0243254`, inside the 32 SW taps), `hw_l2 = 0.09817`, `sw_l2 = 0.08343`, seamless transition across `369 -> 370`.
  - Left (`0x967FE..0x9698F`): 362/402 nonzero, peak at index 302 (`+0.0169915`, inside the 370 HW taps), `hw_l2 = 0.09420`, `sw_l2 = 0.01328`.
- **Pass alignment:** On pass `8m`, `0x12112C` writes `0x7` to `FIR0_CTL1`, reads `INIDX`/`OIFIR` saved back by the previous `FIR0` run (`0xE31F1/ED`, `0xE35E9/E5`) into `c[-10]`/`c[-8]`, and writes `0x107` to `FIR0_CTL1`. `FIR0` computes `O[16m .. 16m+15]` from `x[16m .. 16m+384]` (370 taps) and saves back `INIDX += 32` (mod `0x32A`), `OUTIDX += 32` (mod `0x40`). Over passes `8m..8m+7`, `0x1237F8` writes `2^-7 * x` at `c[-10] + 770` (sample `+385`), computes the 32-tap SW FIR over `x[n-31..n]`, and adds `c[-8] - 32` (`O[16(m-1)..16m-1]`), aligning `x[n-401..n-32]` (HW) + `x[n-31..n]` (SW) with zero gap and zero overlap.

## 3. Single-note B3 held-window & Part A `organ_b3` clip comparison

Convention of `tools/compare_core_lle.py` (mono mix, held window `0.0875..0.2375 s` after onset, DAC = host `x` + 6.02 dB; band shares re `20 Hz..21 kHz`), note 60, velocity 100 (`ticks=9000`, `NS4_LLE_CORE_ALIAS=pno1:pno2`, `NS4_LLE_STRIP_TX=pno2:c0000:fx1:2`):

| Run | Peak dBFS | Held RMS | DAC RMS | sub 20-100 | low 100-400 | mid 400-2k | p1.5-3k | p2-8k | br3-8k |
|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| LLE Chords base (`pno1`) | -29.14 | -35.60 | -29.58 | -26.2 | -0.3 | -11.3 | -22.9 | -51.7 | -55.7 |
| LLE Chords base (`host`) | -43.64 | -50.18 | -44.16 | -26.2 | -0.3 | -11.3 | -23.0 | -51.9 | -55.9 |
| LLE Chords pump(saw) (`pno1`) | -30.80 | -42.13 | -36.11 | -34.1 | -4.0 | -11.9 | -3.4 | -2.8 | -12.1 |
| LLE Chords pump(saw) (`host`) | -44.58 | -56.60 | -50.58 | -34.3 | -4.2 | -12.2 | -3.3 | -2.7 | -11.6 |
| **LLE Chords `fir(402)` (`pno1`)** | **-22.65** | **-29.42** | **-23.40** | -30.8 | -0.2 | -13.3 | **-24.2** | **-51.3** | **-56.5** |
| **LLE Chords `fir(402)` (`host`)** | **-37.14** | **-44.00** | **-37.98** | -30.8 | -0.2 | -13.3 | **-24.2** | **-51.4** | **-56.5** |
| LLE OldForest base (`host`) | -29.35 | -35.92 | -29.90 | -25.7 | -0.3 | -11.7 | -49.4 | -51.0 | -56.3 |
| LLE OldForest `fir(402)` (`host`) | -24.44 | -31.49 | -25.47 | -28.0 | -0.1 | -15.8 | -45.2 | -45.3 | -52.4 |
| Native Chords `default` | -12.46 | -22.19 | -22.19 | -43.6 | -2.4 | -3.7 | -19.1 | -49.8 | -57.0 |
| Native Chords `fw+rotary` | -11.03 | -21.09 | -21.09 | -42.4 | -2.3 | -3.9 | -28.3 | -45.1 | -52.6 |
| Native Chords `fw+leslie(adv)` | -20.67 | -29.12 | -29.12 | -43.6 | -1.6 | -5.2 | -32.8 | -37.7 | -47.5 |
| Native Chords `fw+leslie(ringfw)` | -23.04 | -36.63 | -36.63 | -49.2 | -6.0 | -8.2 | -6.9 | -2.4 | -4.3 |

Against the Part A `organ_b3` hardware clip (`tools/dsp_lane_vs_hw.py --segment organ_b3 --slice-s 1.8`, hw RMS `-24.35 dBFS`, centroid `338.2 Hz`, stereo width `0.271`):
- `LLE Chords fir(402) pno1`: centroid `242.6 Hz`, width **`0.277`**, `low +0.9`, `mid +2.0`, `bril +0.8`, `pres +14.9`, `sub +38.0` (single C4 note vs multi-note clip), `gap 11.33` (vs `pump(saw)` centroid `1838.3 Hz`, width `0.793`, `bril +43.4`, `gap 20.19`).
- `tools/emu_vs_hw.py` merged-stream baseline (`--events-from transkun --merge-gap 0.3`): native `default` scores `4.04` (`pres -3.0`, `bril +1.3`), `leslie-fw` scores `5.80` (`pres +4.8`, `bril +5.7`).

## 4. 26-organ-program census (`pno1` tap programs vs native B3/organ)

Every `pno1`-selected organ program from [chain-tap-census](chain-tap-census.md) (`NS4_LLE_FX_INSTALL=1000,25`, `NS4_LLE_FIR_ACCEL=1`, `NS4_LLE_CORE_ALIAS=pno1:pno2`, `NS4_LLE_STRIP_TX=pno2:c0000:fx1:2`, note 60, vel 100, held window `0.0875..0.2375 s`):

| Program | Model | Rot | Amp | LLE status | LLE `pno1` DAC | LLE `host` DAC | Nat `def` | Nat `b3w` | Nat `b3w+les(adv)` | Nat `fw+les(adv)` | `p1.5-3k` LLE | `p1.5-3k` `b3w` | `p1.5-3k` `les(adv)` |
|---|---|---:|---:|---|---:|---:|---:|---:|---:|---:|---:|---:|---:|
| Bank D/Windhoek B3 II | B3 | 1 | 1 | ok | -22.08 | -31.19 | -10.75 | -17.56 | -22.42 | -11.74 | -53.7 | -43.3 | -35.6 |
| Bank B/Solo n Walk B3 | B3 | 1 | 1 | ok | -11.86 | -26.44 | -16.15 | -25.48 | -35.05 | -23.85 | -51.3 | -43.6 | -34.6 |
| Bank A/B3 Shade | B3 | 1 | 0 | ok | -21.20 | -35.78 | -15.25 | -26.27 | -35.56 | -24.23 | -51.3 | -50.5 | -39.7 |
| Bank E/Ready ta Scream | B3 | 1 | 0 | ok | -19.43 | -34.01 | -15.34 | -25.09 | -34.24 | -23.95 | -52.2 | -45.0 | -35.3 |
| Bank A/B3 Chords n Solo | B3 | 1 | 0 | ok | -23.40 | -37.98 | -22.19 | -33.44 | -41.00 | -29.12 | -24.2 | -25.5 | -28.9 |
| Bank B/Cathedral Pipes | Pipe2 | 0 | 0 | pass_limit | silent* | silent* | -23.10 | -20.04 | -20.04 | -25.07 | n/a | -19.2 | -19.2 |
| Bank C/Farfisa II | Farfisa | 0 | 1 | ok | -17.68 | -28.35 | -17.29 | -17.29 | -17.29 | -16.78 | -12.0 | -3.3 | -3.3 |
| Bank B/B3 Bassline | B3 | 1 | 0 | ok | -24.59 | -39.17 | -21.98 | -33.94 | -39.50 | -26.03 | -34.2 | -33.2 | -29.6 |
| Bank A/Vintage Vox J3 | Vox | 0 | 1 | ok | -28.51 | -43.09 | -32.60 | -21.13 | -21.13 | -21.11 | -11.0 | -10.3 | -10.3 |
| Bank F/B3 Praise Bass | B3 | 1 | 0 | ok | -20.13 | -32.13 | -23.74 | -34.23 | -37.14 | -25.22 | -46.4 | -41.9 | -33.1 |
| Bank A/B3 Old Forest | B3 | 0 | 1 | ok | -16.08 | -25.47 | -17.62 | -26.54 | -26.54 | -16.68 | -45.0 | -38.7 | -38.7 |
| Bank D/B3 Reggae | B3 | 1 | 0 | ok | -21.76 | -36.34 | -24.65 | -33.97 | -36.83 | -26.09 | -24.5 | -26.7 | -22.4 |
| Bank F/Vox DC5 | Vox | 0 | 1 | pass_limit | silent* | silent* | -36.95 | -22.66 | -22.66 | -22.14 | n/a | -5.2 | -5.2 |
| Bank D/Door Knob | Vox | 0 | 1 | pass_limit | silent* | silent* | -31.75 | -19.56 | -19.56 | -18.49 | n/a | -6.2 | -6.2 |
| Bank C/B3 70s Rock | B3 | 1 | 1 | ok | -18.36 | -32.93 | -21.23 | -20.53 | -24.72 | -21.36 | -32.4 | -21.1 | -39.9 |
| Bank C/Vox Rising Sun | Vox | 0 | 1 | pass_limit | silent* | silent* | -34.79 | -18.77 | -18.77 | -18.31 | n/a | -8.0 | -8.0 |
| Bank D/Vox Inna-Gadda | Vox | 0 | 1 | ok | -37.03 | -51.62 | -38.73 | -11.88 | -11.88 | -11.61 | -16.4 | -2.8 | -2.8 |
| Bank B/B3 Dual Samba | B3 | 1 | 0 | ok | -19.65 | -34.23 | -22.23 | -33.70 | -34.70 | -20.19 | -15.1 | -11.4 | -8.3 |
| Bank A/Tiny Transistor | Farfisa | 0 | 1 | ok | -14.09 | -28.67 | -16.32 | -16.32 | -16.32 | -15.75 | -16.4 | -9.5 | -9.5 |
| Bank E/Vox Im Down | Vox | 0 | 1 | ok | -33.21 | -47.80 | -35.90 | -16.84 | -16.84 | -16.43 | -7.8 | -4.6 | -4.6 |
| Bank A/B3 Praise Split | B3 | 1 | 0 | ok | -23.08 | -37.67 | -24.73 | -38.12 | -40.96 | -25.55 | -12.3 | -13.6 | -12.2 |
| Bank A/The Gospel II | B3 | 1 | 0 | ok | -24.33 | -37.33 | -23.62 | -36.17 | -41.39 | -27.13 | -22.1 | -23.4 | -21.0 |
| Bank A/B3 Jazz Split | B3 | 1 | 0 | ok | -19.44 | -33.91 | -21.38 | -31.53 | -34.18 | -23.90 | -52.0 | -41.2 | -31.9 |
| Bank C/Vox Like Me | Vox | 0 | 1 | ok | -27.35 | -41.93 | -30.25 | -16.36 | -16.36 | -15.94 | -2.1 | -5.7 | -5.7 |
| Bank E/B3 Squabble | B3 | 1 | 0 | ok | -24.88 | -39.47 | -26.04 | -37.34 | -39.75 | -26.62 | -9.7 | -11.1 | -13.7 |
| Bank F/B3 Meditation II | B3 | 1 | 0 | ok | -27.82 | -40.06 | -22.79 | -25.06 | -25.82 | -26.21 | -15.6 | -9.3 | -8.4 |

\* `pass_limit`: `pno1` hit the per-pass step limit (`7183..9944` steps at pass `1114 / 5204 / 7316`) when all 18 PNO1 stage slots were installed (`FX_INSTALL=1000,25`).

**Group summary (`native - lle_pno1 DAC`):**
- **All B3 (`n = 16`):** RMS delta `default` `+0.52` dB mean (`-1.35` median), `B3Wheels` `-8.80` dB mean (`-11.15` median), `B3Wheels + --leslie firmware --leslie-ring advance` `-13.23` dB mean (`-14.89` median), `--firmware-all + --leslie firmware` `-2.49` dB mean (`-2.90` median). `1.5–3 kHz` presence share delta: `default` `+6.54` dB, `B3Wheels` `+3.90` dB, `B3Wheels + --leslie firmware` `+6.78` dB (`2–8 kHz`: `+8.44` dB; `3–8 kHz`: `+4.56` dB).
- **Vox ok (`n = 4`):** `default` `-2.84` dB RMS (`1.5–3 kHz` `-0.56` dB); Farfisa ok (`n = 2`): `-0.92` dB RMS (`1.5–3 kHz` `+7.80` dB).

## 5. Implications & Follow-ups

- **Part A (OQ42, row 9) LLE chain is now faithful:** `NS4_LLE_FX_INSTALL=1000,25` + `NS4_LLE_FIR_ACCEL=1` runs the firmware's 402-tap Leslie cabinet convolution on `pno1` without the 8-pass sawtooth and matches the hardware `organ_b3` clip's stereo width (`0.277` vs `0.271`) and brilliance (`+0.7` dB). No native default flips here (D22).
- **Follow-ups:**
  1. Part B (separate PR): trace FX core 2 input strip and account for the 6.2 dB Vox residual (`audio-remaining.md` row 25).
  2. Separate `fw_leslie*` PR: add the 370-tap `FIR0` tail (`0x96634..0x967A5` / `0x967FE..0x9696F`) to native `FwLeslieE40` so `--leslie firmware` stops missing the cabinet body and level (`-13.23` dB mean gap vs LLE `pno1`).
  3. ~~Serve real boot-time DSP slot-count reads~~ done opt-in by D310 (`NS4_LLE_BOOT_POOLS=1`, [lle-boot-slot-counts](lle-boot-slot-counts.md)); the real read is `0xC0011B60` at `0xC0228394`, not `0xC02281BC`.
  4. Multi-note LLE replay of the Part A `organ_b3` stream (`emu_vs_hw`) and a controlled single-note hardware B3 clip.

## Reproduce

```powershell
$env:CARGO_TARGET_DIR='C:\tmp\target-leslie-chain'
cargo test -p nord-sharc -p nord-lle --lib
cargo build --release -p nord-tools --bin lle_golden
$env:NS4_LLE_FX_INSTALL='1000,25'
$env:NS4_LLE_FIR_ACCEL='1'
$env:NS4_LLE_CORE_ALIAS='pno1:pno2'
$env:NS4_LLE_STRIP_TX='pno2:c0000:fx1:2'
C:\tmp\target-leslie-chain\release\lle_golden.exe --dir C:\tmp\leslie_a --scenario pno-key --ticks 9000 --wav C:\tmp\leslie_a\out_fir
```
