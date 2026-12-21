# LLE vs native reverb comparison (`NS4_LLE_BOOT_POOLS=1`)

- **Checked:** 2026-12-20
- **Sources (local, never committed):** OS v1.66 images in `C:/tmp/lledir5` (`lle_golden --scenario pno-key --ticks 20000` with `NS4_LLE_BOOT_POOLS=1`, `NS4_LLE_FIR_ACCEL=1`, `NS4_LLE_CORE_ALIAS=pno1:pno2`, `NS4_LLE_STRIP_TX=pno2:c0000:fx1:2`, `NS4_LLE_FX_INSTALL=2600,50`, `NS4_LLE_FX_EDIT=1BA=<type>`), listening WAVs written to `C:/tmp/reverb-lle-listen` (not committed). No hardware reverb tail clip exists locally (`.reference/` holds no isolated Cathedral release clip; `C:/tmp/ref/white-grand-cathedral3.wav` is absent).
- **Tools:** `cargo +1.100.0 run --release -p nord-tools --bin reverb_lle_compare -- --mix 1.0 --listen-dir C:\tmp\reverb-lle-listen` (and `--mix 0.299`; external WAV inspection via `--wav PATH [--dry-wav PATH]`, omitting `wet/dry` as `n/a` when no separate `--dry-wav` reference is supplied), reusing `nord_tools::reverb_measure` and new `nord_tools::reverb_lle_metrics`. Builds on [lle-program-reverb](lle-program-reverb.md) s6 (D349), [reverb-fw-vs-hw](reverb-fw-vs-hw.md) (D145), [reverb-stage-gain](reverb-stage-gain.md) (D157), and [fx-defaults-reset-split](fx-defaults-reset-split.md) (D347).

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. Full multi-chip LLE (`NS4_LLE_BOOT_POOLS=1`, `pno-key`, 20,000 ticks)

Each run completed 36,168 frames (0.833 s at 43,402.34 Hz) with `nonfinite=0` and `fx2` silent (FX Core 1 carries the bus).

| Run (`1BA`) | Host hash | Peak (hex) | Note `0.20–0.30 s` | `0.40–0.50 s` | `0.50–0.65 s` (width, corr) | `0.65–0.83 s` tail (width, corr) |
|---|---|---:|---:|---:|---:|---:|
| control (no edit) | `389d8216d4cfb1d0` | `3d89e52c` | `-30.71 dB` (0.177) | `-30.66 dB` | `-38.33 dB` (0.190, `+0.952`) | `-57.44 dB` (0.042, `+0.996`) |
| BoothPredelay (`3`) | `0f5da620daf9f4f7` | `3db4af81` | `-31.98 dB` (0.470) | `-33.02 dB` | `-37.99 dB` (0.828, `+0.222`) | `-48.10 dB` (1.230, `-0.231`) |
| Hall (`8`) | `622ccdbbfaa20324` | `3d851c66` | `-30.24 dB` (0.153) | `-31.29 dB` | `-39.29 dB` (0.353, `+0.818`) | `-44.79 dB` (1.425, `-0.429`) |
| Cathedral (`10`) | `eaf05c4c18acc6da` | `3d89dd02` | `-30.87 dB` (0.195) | `-31.09 dB` | `-38.32 dB` (0.276, `+0.879`) | `-43.55 dB` (1.483, `-0.451`) |

- **VERIFIED (LLE runs):** With `NS4_LLE_BOOT_POOLS=1`, the tail (`0.65–0.83 s`) rises over control by `+9.34 dB` (BoothPredelay), `+12.65 dB` (Hall), and `+13.89 dB` (Cathedral). Stereo width jumps from mono (`0.042`, `corr +0.996`) to wide decorrelated/out-of-phase (`1.230–1.483`, `corr -0.231..-0.451`).
- **EMPIRICAL (onset timing):** BoothPredelay opens stereo width already in `0.50–0.65 s` (`0.828`), while Hall (`0.353`) and Cathedral (`0.276`) stay narrow until `0.65–0.83 s`, consistent with the longer pre-delays of Hall and Cathedral.

## 2. Firmware oracle (`FwReverbMulti`) vs native FDN (identical dry inputs, 48 kHz)

`reverb_lle_compare` renders impulse (`2^19` frames), held C-major triad (`0.5 s` gate, `4 s` total), and deterministic noise burst (`50 ms` gate, `4 s` total). `fw_oracle` is word-for-word VERIFIED against `sharc-fx` (`tests_fw_rvbm_golden.rs`, `tests_fw_rvbm_long.rs`).

### Impulse, `mix = 1.0` (wet only)

| Type | Path | First echo (ms) | T60 (s) | T60 bands `60-250 / 250-500 / 500-1k / 1-2k / 2-4k / 4-8k` (s) | Flatness | Wet/dry (dB) | Width (corr) |
|---|---|---:|---:|---|---:|---:|---|
| Booth | fw | 81.0 | 0.56 | `0.58 0.60 0.53 0.56 0.55 0.55` | 0.000 | -20.8 | 0.868 (`+0.146`) |
| Booth | fdn | 16.9 | 0.18 | `0.23 0.28 0.22 0.23 0.21 0.16` | 0.319 | -12.0 | 0.759 (`+0.270`) |
| BoothPre | fw | 169.6 | 0.56 | `0.56 0.60 0.55 0.55 0.55 0.55` | 0.000 | -20.8 | 0.933 (`+0.072`) |
| BoothPre | fdn | 51.9 | 0.18 | `0.23 0.28 0.22 0.23 0.21 0.16` | 0.502 | -12.0 | 0.758 (`+0.270`) |
| Room | fw | 102.2 | 0.75 | `0.69 0.77 0.75 0.71 0.74 0.72` | 0.000 | -18.9 | 0.960 (`+0.042`) |
| Room | fdn | 29.1 | 0.60 | `0.80 0.81 0.75 0.66 0.54 0.36` | 0.111 | -11.4 | 0.756 (`+0.273`) |
| RoomPre | fw | 226.9 | 0.69 | `0.68 0.68 0.68 0.71 0.72 0.71` | 0.000 | -18.9 | 0.936 (`+0.068`) |
| RoomPre | fdn | 64.1 | 0.60 | `0.80 0.81 0.75 0.67 0.54 0.36` | 0.233 | -11.4 | 0.757 (`+0.271`) |
| Stage | fw | 101.7 | 0.89 | `0.85 0.86 0.90 0.91 0.89 0.91` | 0.000 | -18.5 | 0.876 (`+0.136`) |
| Stage | fdn | 43.1 | 1.55 | `1.99 2.04 1.93 1.59 1.13 0.67` | 0.043 | -10.9 | 0.753 (`+0.276`) |
| Hall | fw | 179.9 | 1.20 | `1.20 1.18 1.25 1.15 1.19 1.19` | 0.000 | -19.4 | 0.975 (`+0.026`) |
| Hall | fdn | 59.8 | 3.44 | `4.64 4.50 3.96 3.17 2.05 1.09` | 0.035 | -10.4 | 0.754 (`+0.275`) |
| Cathedral | fw | 252.2 | 1.19 | `1.20 1.18 1.23 1.17 1.18 1.18` | 0.000 | -19.4 | 0.977 (`+0.024`) |
| Cathedral | fdn | 77.2 | 7.97 | `10.11 9.67 8.40 5.98 3.51 1.61` | 0.041 | -9.7 | 0.753 (`+0.277`) |
| Cath Chorale | fw | 252.2 | 1.21 | `1.17 1.19 1.24 1.20 1.20 1.21` | 0.000 | -19.6 | 0.951 (`+0.052`) |
| Cath Chorale | fdn | 77.3 | 8.26 | `10.11 10.05 9.17 7.12 4.43 2.04` | 0.075 | -9.5 | 0.765 (`+0.262`) |

### Held chord (`0.5 s` gate) and noise burst (`50 ms` gate), `mix = 1.0`

| Type | Path | Chord T60 (s) | Chord wet/dry (dB) | Chord width (corr) | Burst echo (ms) | Burst T60 (s) | Burst wet/dry (dB) | Burst width (corr) |
|---|---|---:|---:|---|---:|---:|---:|---|
| Booth | fw | 0.46 | -10.0 | 1.578 (`-0.428`) | 81.1 | 0.56 | -20.4 | 0.860 (`+0.154`) |
| Booth | fdn | 0.27 | -26.7 | 0.768 (`+0.265`) | 50.0 | 0.18 | -13.9 | 0.708 (`+0.333`) |
| Room | fw | 0.86 | -8.2 | 1.352 (`-0.293`) | 102.3 | 0.74 | -18.8 | 0.988 (`+0.013`) |
| Room | fdn | 0.82 | -23.0 | 0.643 (`+0.487`) | 50.0 | 0.60 | -11.9 | 0.759 (`+0.269`) |
| Hall | fw | 1.27 | -6.0 | 0.982 (`+0.019`) | 180.6 | 1.20 | -19.3 | 0.997 (`+0.004`) |
| Hall | fdn | 4.55 | -12.7 | 1.237 (`-0.270`) | 59.8 | 3.41 | -10.5 | 0.758 (`+0.270`) |
| Cathedral | fw | 1.29 | -5.7 | 0.898 (`+0.108`) | 253.0 | 1.19 | -19.3 | 0.998 (`+0.002`) |
| Cathedral | fdn | 7.28 | -6.7 | 0.461 (`+0.649`) | 77.2 | 7.44 | -9.8 | 0.746 (`+0.286`) |

At `mix = 0.299` (OQ34 bare-layer firmware default, `kRvbAmt = 38`), `fw_oracle` impulse wet/dry drops by `-16.5 dB` (`Hall`/`Cathedral` `-35.9 dB`) versus native FDN `-10.5 dB` (`-20.9 / -20.2 dB`), a **15.0–15.7 dB** wet-level deficit. (Note: at `mix = 0.299` the initial `burst` tail skip of 2400 caught the last 4 frames of dry latency; `reverb_lle_compare.rs` now skips `+64` frames past the gate.)

## 3. Root-cause trace in firmware words (`fw_rvbm_words.rs`, `boot_pools.rs`)

| Parameter | Firmware (`0x120FDB` / `0x120D8A`, `fw_rvbm_words.rs`) | Native FDN (`reverb.rs`, `reverb_variation.rs`) | Tag |
|---|---|---|---|
| Buffer lengths | DM ring `0x0C44` (3,140 words), SDRAM line `0x5000 << 1 = 0xA000` (40,960 words / 20,480 packed pairs), served at `0xC011738C` / `0xC0117770` | `FDN_BUF_LEN = 8192`, `FDN_DELAYS = [1399, 1747, 2113, 2551]` | VERIFIED (fw), ASSUMED (fdn) |
| Feedback `c[-27]` | `0.21` (Booth/Room), `0.28` (Stage), `0.35` (Hall/Cathedral); Hall and Cathedral share tap offsets (`140..500`) | `decay_gain`: `0.52`, `0.72`, `0.83`, `0.89`, `0.935` | VERIFIED (fw), ASSUMED (fdn) |
| Pre-delay `0x9438d` | Booth `262`, BoothPre `1324` (`+1062` = **97.9 ms** at 10,850.6 Hz); Room `270`, RoomPre `1766` (`+1496` = **137.9 ms**); Hall `920`, Cath `1788` | `PREDELAY_VARIATION_SEC = 0.035` (**35 ms**) for both Booth and Room | VERIFIED (fw), ASSUMED (fdn) |
| Filtering / damping | Flat RT60 across 6 octave bands; three fs/4 Butterworth biquads + tap low-pass roll off 8–16 kHz by `-34 to -38 dB` (`flatness = 0.000`) | One-pole HF damping `damp = 0.42` (Normal): Cathedral `10.11 s` (60–250 Hz) to `1.61 s` (4–8 kHz) | VERIFIED (fw), ASSUMED (fdn) |
| Modulation (`0xC1A79`, `0xC1A7C`) | Normal `lfo_inc = 0x01828d`, `dep = 34.72`; Chorale exactly `2x` inc (`0x03051a`), `4x` dep (`138.89`) | Normal `0.42 Hz / 1.5 smp`; Chorale `0.75 Hz / 8.0 smp` (`1.79x / 5.33x`) | VERIFIED (fw), ASSUMED (fdn) |

## 4. Opt-in native correction (D22 / D136 guard)

Added opt-in `LayerFxChain::fw_reverb_predelay: bool` (default `false`, D355): when `true`, Booth and Room `VARIATION` replace the `ASSUMED` 35 ms `PREDELAY_VARIATION_SEC` with the `VERIFIED` `0x9438d` deltas (`FW_BOOTH_PREDELAY_SEC = 1062 / 10850.586 = 97.9 ms`, `FW_ROOM_PREDELAY_SEC = 1496 / 10850.586 = 137.9 ms`). Directly confirmed by `reverb_lle_compare` (`FwReverbMulti` oracle) with variation ON vs OFF: Booth first echo shifts `81.0 -> 169.6 ms` (`+88.6 ms` at 48 kHz = `+97.99 ms` at real `43,402.34 Hz`, burst `81.1 -> 169.8 ms`), Room shifts `102.2 -> 226.9 ms` (`+124.7 ms` at 48 kHz = `+137.91 ms` at real `43,402.34 Hz`, burst `102.3 -> 227.0 ms`). Across non-variation types, firmware first echo is **2.4–4.8×** later than the native FDN (`Stage 101.7 / 43.1 = 2.4×`, `Booth 81.0 / 16.9 = 4.8×`). Note: `PREDELAY_LEN = 8192` clamps Room's `137.9 ms` above ~59.4 kHz (96 kHz would need `13,236` samples). Default renders remain bit-identical.

## 5. Hardware reference status & OQ34 decision input

- No isolated hardware reverb tail clip exists locally in `.reference/` or `C:/tmp/ref/`.
- The earlier listening verdict (engine FDN preferred over `--firmware-reverb` on White Grand Cathedral 3) aligns with the structural gap: firmware Hall/Cathedral share a flat `1.2 s` tail (`1.32 s` at real 43,402.34 Hz) with `180–252 ms` pre-delay, `flatness = 0.000`, and `-15.0 to -15.7 dB` less wet energy at `mix = 0.299` than the native FDN (`3.4 / 8.0 s`).
- **OQ34:** `reverb_mix` stays `0.15` by default behind `--fx-defaults-firmware` (`0.299`). Do not flip `--firmware-reverb` or `reverb_mix` to default until an isolated hardware Cathedral tail clip confirms the real wet level and tail length.
