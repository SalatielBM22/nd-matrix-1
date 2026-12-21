# FM and Wavetable synth parity: native core vs LLE (`pno2` `--synth-tap`)

- **Checked:** 2026-12-20 (baseline measured at `ba64e95b8`; post-fix FM `core_fw` rows re-measured on branch `agy/lle-synth-fm-wt` after the `STAGE_RATE = 2 * F_SY` fix, OS v1.66, `cargo +1.100.0` release build)
- **Sources (local, never committed):** `Nord Stage 4 Factory Restore RevK v1.66.ns4b` (384 programs), `Update Nord Stage 4 OS v1.66.exe`, `C:\tmp\lledir6` golden images (`FX`, `ORG`, `PNO`, `SMP`, `SY`, `boot_log.jsonl`, `arm/bank0_{CODE,SRAM}.bin`, `arm/eeprom.bin`), `lle_engine_run --master-clock --synth-tap --probe` with `NS4_LLE_SY_LAYERS=1`, `ns4 render-patch`, `tools/compare_core_lle.py`, `tools/make_program_eeprom.py`, `sharc-disasm` on `C:\tmp\lledir6\PNO\core2_sram.bin`. No firmware bytes, sample data, or WAVs are committed.
- **Question:** Across representative factory FM and Wavetable programs, how closely does `crates/nord-core` (default placeholder and opt-in firmware voice paths `--synth-fw-fm` / `--synth-wave-tables`) match the LLE (`lle_engine_run --master-clock --synth-tap`, `NS4_LLE_SY_LAYERS=1`), and what firmware causes drive the largest FM and Wavetable gaps?

Tags follow `.agents/rules/provenance-in-code.md`. Real-time speed is out of scope; offline fidelity only.

## 1. Factory census and representative sample

Scanning all 384 `.ns4p` entries with `ns4 convert --to-json` yields:
- **FM:** 39 enabled layers across 26 unique programs (`FM-H` `osc_type=1`, `FM-I` `osc_type=2`).
- **Wavetable:** 15 enabled layers across 13 unique programs (`osc_type=3`).

Representative 10-program set (5 FM + 5 Wavetable), covering pure synth-only (`SY-ONLY`), single-layer open/no-filter, multi-layer, `FM-H`/`FM-I`, arp/no-arp, and unison `0..2`:

| Engine | Program | Layers / type | Filter | Unison | Arp |
|---|---|---|---|---|---|
| FM | `Program/Bank F/Synth Clarinet.ns4p` | A (`FM-H`, c=0, w=2) | OFF | 0 | F |
| FM | `Program/Bank A/Felt Upright.ns4p` | A (`FM-H`, c=1, w=13) | Lp24 @ 32 kHz | 0 | F |
| FM | `Program/Bank B/FM Cloud Whl.ns4p` (`SY-ONLY`) | A (`FM-I`, c=3, w=23), B (`FM-I`, c=2, w=31), C (`FM-H`, c=4, w=17) | Lp24/Lp12 | 0,1,1 | F,T,T |
| FM | `Program/Bank B/Dyn FM Keys.ns4p` | A/B/C (`FM-H`, c=3/4/2, w=16/13/12) | Lp12 @ 494/370/147 | 1,0,2 | F |
| FM | `Program/Bank A/Boxxx.ns4p` | B (`FM-H`, c=1, w=15) + A/C Analog | BP @ 622 | 0 | T |
| WT | `Program/Bank D/Broken Chip.ns4p` (`SY-ONLY`) | A/B/C (`WT`, c=2, w=2/13/13) | Lp12 @ 349/466/466 | 0,0,0 | F |
| WT | `Program/Bank F/Gravity Whl.ns4p` (`SY-ONLY`) | A (`WT`, c=2, w=0) + B/C Analog | HP @ 69 | 2 | F |
| WT | `Program/Bank F/Dreamy Syn Tines.ns4p` | A (`WT`, c=0, w=3) | Lp24 @ 698 | 0 | F |
| WT | `Program/Bank F/90s Organ.ns4p` | A (`WT`, c=3, w=0) + B/C Analog | Lp24 @ 32 kHz | 0 | F |
| WT | `Program/Bank F/Shiny Synth Keys.ns4p` | A (`WT`, c=4, w=0) | Lp24 @ 1400 | 2 | F |

## 2. Measurement results (MIDI 60, vel 100, 20,000 ticks @ 24 kHz)

LLE command: `NS4_LLE_SY_LAYERS=1 lle_engine_run --dir DIR --ticks 20000 --runs 1 --note-on 1500:60:100 --note-off 14000:60 --boot-log boot_log.jsonl --volume 127 --master-clock --synth-tap --probe pno2:0xC1F89:8 --wav lle.wav`. Native: `ns4 render-patch ENTRY --backup BK --note 60 --velocity 100 --frames 40000 --hold 25000 --wav out.wav` with `--no-synth-fw-fm` / `--synth-fw-fm` (FM) or `--no-synth-wave-bank` / `--synth-wave-tables OS_EXE` (WT).

**`fx1` / `pno2` gain varies by program (not flat):** `fx1_rms / pno2_rms` ranges from **`-16.4 dB` (`0.1511`) to `-30.3 dB` (`0.0305`)**, a `13.9 dB` spread across the 9 sounding programs (from `lle_engine_run`'s per-stage summary line): `Synth Clarinet`, `Dreamy Syn Tines`, `90s Organ` `-16.4 dB`; `Broken Chip` `-20.9 dB`; `Gravity Whl` `-21.3 dB`; `Shiny Synth Keys` `-22.6 dB`; `Dyn FM Keys` `-23.9 dB`; `Boxxx` `-27.5 dB`; `FM Cloud Whl` `-30.3 dB`.

| Program | Variant | Core RMS (dBFS) | LLE host RMS (dBFS) | `pno2` RMS (dBFS) | `fx1/pno2` (dB) | `d(host-core)` (dB) | Shape \|d\| (dB) | Tilt (dB/oct) | DC host / est. `pno2` (RMS infl. dB) | LLE / core `f_peak` (Hz) | Env corr / err (dB) |
|---|---|---|---|---|---|---|---|---|---|---|---|
| `Synth Clarinet` | `core_def` | -18.4 | -32.7 | -15.4 | -16.4 | -14.3 | 21.2 | +6.8 | -0.0001 / -0.000 (+0.0) | 263.3 / 260.0 | 0.44 / 12.7 |
| `Synth Clarinet` | `core_fw` (after fix) | -30.4 | -32.7 | -15.4 | -16.4 | -2.3 | 23.0 | -8.3 | -0.0001 / -0.000 (+0.0) | 263.3 / **260.0** | 0.47 / 11.5 |
| `Felt Upright` | `core_def` / `core_fw` | -20.2 | silent | silent | n/a | n/a | n/a | n/a | 0 / n/a | n/a | n/a |
| `FM Cloud Whl` | `core_def` | -39.7 | -37.7 | -6.2 | -30.3 | +1.9 | 12.6 | -3.0 | -0.0072 / -0.235 (+1.0) | 263.3 / 263.3 | 0.44 / 6.9 |
| `FM Cloud Whl` | `core_fw` (after fix) | -58.2 | -37.7 | -6.2 | -30.3 | +20.4 | 13.4 | -5.8 | -0.0072 / -0.235 (+1.0) | 263.3 / 1570.0 | 0.41 / 8.7 |
| `Dyn FM Keys` | `core_def` | -22.7 | -35.3 | -10.1 | -23.9 | -12.6 | 21.1 | +9.2 | +0.0076 / +0.119 (+0.4) | 260.0 / 263.3 | 0.52 / 9.7 |
| `Dyn FM Keys` | `core_fw` (after fix) | -37.3 | -35.3 | -10.1 | -23.9 | +2.0 | **15.7** | +8.0 | +0.0076 / +0.119 (+0.4) | 260.0 / 523.3 | 0.51 / 10.0 |
| `Boxxx` | `core_def` / `core_fw` (after fix) | -27.1 | -41.7 | -13.3 | -27.5 | -14.6 | 16.1 | +7.2 | +0.0000 / +0.000 (+0.0) | onset 187.5 ms (arp) / 263.3 | 0.92 / 10.4 |
| `Broken Chip` | `core_def` | -30.7 | -22.6 | -0.8 | -20.9 | +8.1 | 9.7 | +4.7 | +0.0718 / +0.799 (+5.2) | 260.0 / 523.3 | -0.05 / 12.3 |
| `Broken Chip` | `core_fw` | -35.6 | -22.6 | -0.8 | -20.9 | +13.0 | 9.7 | +5.1 | +0.0718 / +0.799 (+5.2) | 260.0 / 523.3 | -0.03 / 12.0 |
| `Gravity Whl` | `core_def` | -38.4 | -36.3 | -13.9 | -21.3 | +2.2 | 15.8 | -3.6 | -0.0001 / -0.001 (+0.0) | 260.0 / 520.0 | 0.44 / 8.3 |
| `Gravity Whl` | `core_fw` | -37.9 | -36.3 | -13.9 | -21.3 | +1.7 | 15.6 | -3.4 | -0.0001 / -0.001 (+0.0) | 260.0 / 520.0 | 0.52 / 7.9 |
| `Dreamy Syn Tines` | `core_def` | -23.6 | -18.2 | -0.9 | -16.4 | +5.4 | 12.6 | +7.2 | +0.1177 / +0.779 (+5.0) | 260.0 / 260.0 | 0.35 / 10.2 |
| `Dreamy Syn Tines` | `core_fw` | -34.8 | -18.2 | -0.9 | -16.4 | **+16.6** | **21.7** | +10.9 | +0.1177 / +0.779 (+5.0) | 260.0 / 523.3 | 0.35 / 10.8 |
| `90s Organ` | `core_def` | -25.3 | -17.9 | -0.6 | -16.4 | +7.4 | 13.2 | +7.4 | +0.1122 / +0.742 (+3.8) | 783.3 / 393.3 | 0.42 / 12.3 |
| `90s Organ` | `core_fw` | -27.6 | -17.9 | -0.6 | -16.4 | +9.7 | 16.7 | +9.4 | +0.1122 / +0.742 (+3.8) | 783.3 / 130.0 | 0.42 / 12.3 |
| `Shiny Synth Keys` | `core_def` | -23.0 | -19.9 | +3.6 | -22.6 | +3.1 | 13.4 | +6.3 | +0.1054 / +1.422 (+5.8) | 260.0 / 260.0 | 0.66 / 7.6 |
| `Shiny Synth Keys` | `core_fw` | -24.2 | -19.9 | +3.6 | -22.6 | +4.3 | 15.8 | +7.5 | +0.1054 / +1.422 (+5.8) | 260.0 / 260.0 | 0.65 / 7.2 |

EMPIRICAL (single run per program, deterministic). `DC host` is the mean of `lle.wav` over `[0.15s, 0.45s]`; `est. pno2` is `DC host / (fx1_rms / pno2_rms)`; `RMS infl.` is `rms_total - rms_ac` in dB over that same window. Note that `LLE host RMS` in the table is `compare_core_lle.py`'s aligned window RMS, while `fx1/pno2` is taken directly from `lle_engine_run`'s per-stage summary line.

Before the `STAGE_RATE = 2 * F_SY` fix (baseline `ba64e95b8`, now stale):
- `Synth Clarinet` `core_fw`: `core_rms=-30.9`, `d(h-c)=-1.8`, `shape=25.2`, `tilt=-2.8`, `f_peak=130.0 Hz`, `h1(261.6)=-114.7 dB`.
- `Dyn FM Keys` `core_fw`: `core_rms=-35.7`, `d(h-c)=+0.4`, `shape=26.2`, `tilt=+15.8`, `f_peak=130.0 Hz`, `high=+32.4 dB`.
- `FM Cloud Whl` `core_fw`: `core_rms=-52.6`, `d(h-c)=+14.8`, `shape=12.9`, `tilt=+2.2`, `f_peak=263.3 Hz`.

After the fix on `Synth Clarinet` `core_fw`: `h@261.6 = [-28.8, -115.0, -115.4, -115.3, -111.8, -105.0, -32.3, -109.3]` (fundamental `-28.8 dB` matches LLE `-29.8 dB` within 1.0 dB; strong `h7 = -32.3 dB` reflects `arm[0] = 8.0` producing `8*f0 ± f0` sidebands instead of `2*f0 ± f0` → `h3`!). On `Dyn FM Keys` `core_fw`, shape error dropped **`26.2 → 15.7 dB` (`-10.5 dB`)** and `high` dropped `+32.4 → +9.9 dB`.

For `Dreamy Syn Tines` (`core_fw`), `sub=+34.3 low=+17.8 mid=+8.8 high=+51.0 air=+72.4` (`lle_host - core`); `h@261.6`: LLE `[-21.8, -37.9, -33.7, -32.6, -45.1, -33.5, -42.0, -35.0]` vs `core_fw` `[-35.7, -35.6, -36.1, -37.3, -97.7, -105.2, -108.5, -107.3]`.

Envelope / release confound across **every** sounding LLE run:
- `release_db_after_off` in `lle.wav` reads `0.0 dB` at `0.0s`, `0.1s`, and `0.2s` after note-off (dropping `-4.9 dB` at `0.3s` only because the 20,000-tick capture ends), whereas `core` decays normally (`Synth Clarinet` `-29.4 dB`, `Broken Chip` `-240 dB`). As noted in [synth-e2e-oracle-vs-native](synth-e2e-oracle-vs-native.md) and [lle-synth-voice-path](lle-synth-voice-path.md), `pno2` `--synth-tap` captures the voice before amp-envelope / filter / layer-gain shaping.

## 3. Root-cause traces (firmware evidence)

### 3.1 Biggest FM gap (`Synth Clarinet`, `Dyn FM Keys`): three findings

| # | Finding | Evidence | Tag |
|---|---|---|---|
| 1 | **Opt-in `FmVoiceStream` played 1 octave low.** `fm_stage1`/`fm_stage2` compute `inc_k = FIX(e_k * a, 31)` and wrap modulo `2^32` with `p0 = f / F_SY` (`DM(0xC1F79) = 0x3bc585c6 = 0.0060279` on `pno2`), so each stage sample advances `0.5 * f / F_SY` cycles. At `STAGE_RATE = 2 * F_SY = 86,804.6875 Hz` (4 samples per pass = 2 bus frames), the fundamental is `f` Hz. `crates/nord-core/src/synth/fw_fm/stream.rs` previously stepped by `F_SY / rate`, putting both `Synth Clarinet` and `Dyn FM Keys` at `130.0 Hz`. | Failing-first unit test `stream_at_48khz_tracks_midi_60_fundamental_at_261_hz` (failed at `130.0 Hz`, passes after `STAGE_RATE = 2.0 * F_SY`). | EMPIRICAL (rate law from `synth-e2e-oracle-vs-native.md` s1 + unit test) |
| 2 | **`FmVoice::select` never updates `inp.arm[0]` (`DM(0xC1599)`).** On `Synth Clarinet` (`FM-H`, cat 0, wave 2), local LLE probe `pno2:0xC1599:12` reads `[2.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 13.0]` (`0x40000000` at `0xC1599`). That `2:1` modulator ratio gives the odd-harmonic clarinet spectrum (`h3 - h1 = -28.7 dB`, `h5 - h1 = -61.5 dB`, `h7 - h1 = -96.5 dB`). `fw_fm/voice.rs:13` is `VERIFIED` for each type's **default captured wave** in `synth-p-words.csv`, where type 49 has `arm[0] = 8.0`; `FmVoice::select(1, 0, 2)` rebuilds the 361-word table for `Sc = 2.0` but leaves `arm[0] = 8.0` (which produces the post-fix `h7 = -32.3 dB` sideband in `core_fw`). | Local `.reference/` + OS v1.66 image required: `NS4_LLE_SY_LAYERS=1 lle_engine_run --dir $pdir --ticks 2000 --runs 1 --note-on 1500:60:100 --boot-log $pdir/boot_log.jsonl --volume 127 --master-clock --synth-tap --probe pno2:0xC1599:12 --probe pno2:0xC167A:8 --probe pno2:0xC1F77:4 --probe pno2:0xC1695:2 --probe pno2:0xC16AA:2`. | EMPIRICAL (local LLE probe) |
| 3 | **FM depth source `DM(-5, I2)` is `DM(0xC1F91)`, not `DM(0xC1695)` (`P[-5]`).** Disassembly of `0x124269` at `0x2485d2` reads `R4 = DM(-5, I2)` (`0xC1F96 - 5 = 0xC1F91`, the live Osc Ctrl word). Earlier D305 probed `0xC1695` (`P[-5]`), saw `0.0`, and concluded `x` was missing. On `Synth Clarinet`, `DM(0xC1695)` reads `0.0`, while `DM(0xC1F91)` reads `0x3e0f74b0` (`0.1401`, peak `0.4975`). | Local `.reference/` + OS v1.66 image required: `sharc-disasm C:\tmp\lledir6\PNO\core2_sram.bin 0x2485B8 0x248610`; `lle_engine_run ... --probe pno2:0xC1F91:2`. | EMPIRICAL (local disassembly + LLE probe) |

### 3.2 Biggest Wavetable gap (`Dreamy Syn Tines`, `Broken Chip`, `90s Organ`, `Shiny Synth Keys`)

| # | Finding | Evidence | Tag |
|---|---|---|---|
| 1 | **P-block words match `fw_wave_words.rs` on `Dreamy Syn Tines` (Unison 0).** Live `pno2` probes read `0xC167A+8`: ratios `[1, 1, 1, 1]`, `0xC168A+8`: weights `[1, 0, 1, 0, 0, 0, 0, 0]`, `0xC16AA+2`: gain `[0.25, 0.25]`, `0xC1F77+4`: `pos=0, p0=0.0060279`. | Local `.reference/` + OS v1.66 image required: `NS4_LLE_SY_LAYERS=1 lle_engine_run --dir $pdir --ticks 2000 --runs 1 --note-on 1500:60:100 --boot-log $pdir/boot_log.jsonl --volume 127 --master-clock --synth-tap --probe pno2:0xC15A5:2 --probe pno2:0xC167A:8 --probe pno2:0xC168A:8 --probe pno2:0xC16AA:2 --probe pno2:0xC1F77:4`. | EMPIRICAL (local LLE probe) |
| 2 | **Hypothesis: the uploaded SDRAM wavetable (`0x08030000`) accounts for the DC offset and missing upper harmonics.** On `Dreamy Syn Tines`, `lle_engine_run`'s routing summary reports **`L2 forwarded 44166`** total words across the 20,000-tick run (vs `17,730` baseline on non-WT programs like `Synth Clarinet`, i.e. `26,436` extra words), and `DM(0xC15A5:2)` reads `[0x08030000, 0x0009631F]` (`0x9631F = 615,199` is the second pointer/descriptor word at `0xC15A6`, not the forwarded count). 4 of 5 WT programs show positive DC (`+0.072` to `+0.118` host, `+0.742` to `+1.422` est. `pno2`), while `core_fw` (`--synth-wave-tables`) drops `h5..h8` below `-97 dB` on `Dreamy Syn Tines` (shape error `21.7 dB` vs placeholder `12.6 dB`). Because the table bytes were not diffed word-for-word here, attributing both effects solely to the SDRAM table remains a hypothesis. | Live probe + `lle_engine_run` `L2 forwarded` counter; consistent with [wave-lle-p-words](wave-lle-p-words.md) s1/s3. | ASSUMED (hypothesis; table diff open) |

### 3.3 Unexplained side finding

- `Felt Upright` (`FM-H`, cat 1, wave 13, `Lp24 @ 32 kHz`, `uni=0`) routes `13,908` messages to `pno2` (matching `Synth Clarinet`'s `13,909`) yet `pno2:0xC1F89` and `pno2` out remain exactly `0.0` across 20,000 ticks. Cause not traced in this pass.

## 4. Fix applied (opt-in only, default audio unchanged)

Only Finding 3.1 #1 (`fw_fm/stream.rs`) is small, strictly opt-in (`--synth-fw-fm`, off by default), and unambiguous:
- Added `pub const STAGE_RATE: f64 = 2.0 * F_SY;` in `crates/nord-core/src/synth/fw_fm/stream.rs` (tagged `EMPIRICAL`).
- Replaced `F_SY` with `STAGE_RATE` in `FmVoiceStream::next_sample`, doc comments, and fallback test names, and updated `at_the_native_rate_the_stream_reproduces_the_stage_exactly`.
- Added failing-first test `stream_at_48khz_tracks_midi_60_fundamental_at_261_hz` (failed at `130.0 Hz`, passes near `261.6 Hz`).
- Updated `fw_fm/voice.rs` doc comments (`STAGE_RATE`, `arm[12]` default-wave scope, and `DM(0xC1F91)` vs `DM(0xC1695)`).
- Default audio (`fw_fm_voice == false`), D22/D136 17-clip mean, and 384-program sweep are unaffected by construction (code path is unreachable when `--synth-fw-fm` is off).

## 5. Implications and follow-ups

1. **FM (`--synth-fw-fm`):** Fix `FmVoice::select` to update `inp.arm[0]` (`DM(0xC1599)`) from `scale(a4, a8)` after verifying across `FM-H` and `FM-I` waves (types 49..53).
2. **FM depth (`x`):** Trace the live writer of `DM(0xC1F91)` (`0.1401` on `Synth Clarinet` when `osc_ctrl` is 0).
3. **Wavetable (`--synth-wave-tables`):** Diff the uploaded SDRAM table at `0x08030000` (`44,166` total L2 words forwarded vs `17,730` baseline on `Dreamy Syn Tines`) against `fw_wave_tables` to test the hypothesis in s3.2 #2 (OQ22). Do not flip D127.
4. **LLE `pno2` silence on `Felt Upright`:** Check whether `Felt Upright` writes to a different chip/channel or stalls before stage A.

## 6. Independent re-measure of the stage rate (2026-12-21)

Fresh Linux container, OS v1.66, factory bank, images built from scratch. The LLE boots with `--keep-boot-ports` and an `Init` EEPROM, not the `boot_log.jsonl` of section 2, so levels and band numbers differ from the table above (only the pitch and harmonic positions are compared here).

| Program | LLE strongest peaks (Hz) | Native `--synth-fw-fm`, `STAGE_RATE = 2 F_SY` | Native, stage stepped at `F_SY` (before) |
|---|---|---|---|
| `Synth Clarinet` | 261.8, 784.8 (-5 dB), 1308.2 (-16 dB) | 261.6, 1831.4 (-4 dB), 2354.6 (-10 dB) | 130.8, 1177.3, 915.7 |
| `Dyn FM Keys` | 523.3, 1570.7, 785.5 | 522.9, 784.1, 261.4 | 130.7, 261.3, 393.0 |

- Fundamental of `Synth Clarinet`: LLE 261.8 Hz, native 261.6 Hz, before 130.8 Hz (ratio 2.000). `compare_core_lle.py` `harm 1` (core / LLE): -29.6 / -29.8 dB after, -100.3 / -29.8 dB before.
- The LLE modulator ratio is 2:1 (odd harmonics 1, 3, 5), native is 8:1 (`h7`, `h9`): Finding 3.1 #2, still open. `DM(0xC1599)` reads 2.0 (`Synth Clarinet`) and 16.0 (`Dyn FM Keys`); `DM(0xC1F91)` peaks at 0.498.
- Shape error `Dyn FM Keys`, before to after: 31.1 to 18.8 dB in this setup (26.2 to 15.7 dB in section 2). `Synth Clarinet`: 21.2 to 23.4 dB, the shape gets no better while `arm[0]` is wrong.
- EMPIRICAL, not VERIFIED: the LLE harness models one pass as 2 SY frames (D116, D121, ASSUMED), so the LLE shares that assumption with `STAGE_RATE`. The check independent of it is that a program at octave 0 must sound MIDI 60 at 261.6 Hz.

```bash
uv run --with unicorn python tools/arm_screens.py boot target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --out target/oled/state.bin
```
```bash
uv run --with unicorn python tools/arm_store.py store target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin --state target/oled/state.bin --name Init --out target/oled/eeprom.bin
```
```bash
uv run python tools/make_program_eeprom.py target/oled/eeprom.bin "$ENTRY" "$DIR/arm/eeprom.bin"
```
```bash
NS4_LLE_SY_LAYERS=1 target/release/lle_engine_run --dir "$DIR" --ticks 20000 --runs 1 --note-on 1500:60:100 --note-off 14000:60 --keep-boot-ports --volume 127 --master-clock --synth-tap --probe pno2:0xC1599:4 --probe pno2:0xC1F91:1 --wav "$DIR/lle.wav"
```
```bash
target/release/ns4 render-patch "$ENTRY" --note 60 --velocity 100 --frames 40000 --hold 25000 --synth-fw-fm --wav "$DIR/native_fw.wav"
```
```bash
uv run python tools/compare_core_lle.py "$DIR/native_fw.wav" "$DIR/lle.wav" --core-off 0.5208 --lle-on 0.0625 --lle-off 0.5833 --f0 261.6256
```

The "before" column is not a flag: set `STAGE_RATE` to `F_SY as f64` in `crates/nord-core/src/synth/fw_fm/stream.rs`, rebuild `ns4`, render, then restore it.

`$ENTRY` is the `.ns4p` extracted from the bank; `$DIR` holds `FX`, `ORG`, `PNO` (`tools/ns4_dsp_images.py`, `tools/ns4_dsp_ldr.py --sram`) and `arm/bank0_{CODE,SRAM}.bin`. Peak frequencies: Hann FFT of 0.35 s from 0.2 s (LLE) and 0.14 s (native).

## Reproduce

```powershell
$env:CARGO_TARGET_DIR = "target/ci1100"
cargo +1.100.0 build --release -p nord-core --bin ns4 -p nord-tools --bin lle_engine_run
# Per program: build arm/eeprom.bin via tools/make_program_eeprom.py, then:
$env:NS4_LLE_SY_LAYERS = "1"
target\ci1100\release\lle_engine_run.exe --dir $pdir --ticks 20000 --runs 1 --note-on 1500:60:100 --note-off 14000:60 --boot-log $pdir\boot_log.jsonl --volume 127 --master-clock --synth-tap --probe pno2:0xC1F89:8 --wav $pdir\lle.wav
target\ci1100\release\ns4.exe render-patch $entry --backup $bk --note 60 --velocity 100 --frames 40000 --hold 25000 --wav $pdir\core_fw.wav --synth-fw-fm
uv run python tools/compare_core_lle.py $pdir\core_fw.wav $pdir\lle.wav --core-off 0.5208 --lle-on 0.0625 --lle-off 0.5833 --f0 261.6256
```
