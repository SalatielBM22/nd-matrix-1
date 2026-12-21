# LLE boot-recall DSP ports: keeping the ARM's real-port writes makes Boxxx layer A peak at 40 Hz (2026-12-20)

- **Checked:** 2026-12-20, OS v1.66, `main` at `ba64e95b8`, branch `agy/lle-synth-boot-recall`.
- **Sources (local, never committed):** `C:/tmp/llesy-noarpA` (Boxxx A:28 with layers B and C off, arp off; ARM image, DSP SRAM images, `arm/eeprom.bin`, blank-EEPROM `boot_log.jsonl`); `C:/tmp/boxxx-listen/boxxx_C_hardware.wav` and `boxxx_C_hardware_minus7.6dB.wav` (`z0UQuhlwkWI` 12 s hardware clip, full mix); `lle_engine_run` built with `cargo +1.100.0` (`CARGO_TARGET_DIR=target/ci1100`); `tools/compare_core_lle.py`. Background: PR #982 (`docs/research/lle-synth-layer-gain-path.md`), [boxxx-synth-level-decomposition](boxxx-synth-level-decomposition.md).
- **Question:** Does enabling `SysBus::capture_real_ports()` before `Machine::boot_system()` allow the Rust LLE to keep the firmware's boot-recall DSP words (`0xC011BA3C -> 0xC011BD60..84 -> 0xC0017088`) without a Python-captured boot log, and how does Boxxx layer A compare before/after and against the local hardware clip?

Tags per `.agents/rules/provenance-in-code.md`. Default behaviour and existing golden digests are untouched (D22, D352).

## 1. Reproduction on `main` (default path drops boot-recall words)

`Arm0::boot_with()` calls `m.boot_system()` without enabling `m.bus.capture_real_ports()`, then `Arm0::from_booted()` calls `m.install_dsp_ports()` (replacing the firmware's real EMIFA comm objects with harness fake ports).

| Run (`C:/tmp/llesy-noarpA`, `--synth-tap --volume 127`) | Messages dumped | `0x28b80ba4` (`DM 0xe02e9`) | `0x28b80bd4` (`DM 0xe02f5`) | Tag |
|---|---|---|---|---|
| Default `lle_engine_run` (no `--boot-log`, 100 ticks) | 3,940 | 0 | 0 | VERIFIED (this run) |
| Default `lle_engine_run` with blank-EEPROM `boot_log.jsonl` (6,000 ticks, note 43 vel 100) | 83,420 | defaults only (`0xcc000000`, `0x6a000000`) | default only (`0x00000000`) | VERIFIED (this run) |
| Opt-in `--keep-boot-ports` (no `--boot-log`, 6,000 ticks, note 43 vel 100) | 85,009 (incl. 290 SY, 1,540 SMP) | `0xdc000000` (3 hits in `pno2.msgs`) | `0x3f152a55` (2 hits in `pno2.msgs`) | VERIFIED (this run) |

Default digest (100 ticks, no `--boot-log`) is bit-identical before and after our change: `ebe73d3f036880b9`.

## 2. Opt-in fix (`NS4_LLE_BOOT_PORTS=1` / `--keep-boot-ports`)

- Added `crates/nord-lle/src/boot_ports.rs` (`BOOT_PORTS_ENV = "NS4_LLE_BOOT_PORTS"`, strict `parse_env` accepting `1`/`true`/`yes`, `enabled`) with unit tests (`boot_machine_with_options_drops_by_default_and_keeps_when_enabled`, `env_flag_is_strict_and_defaults_off`, `boot_with_ignores_process_env_var`).
- Added `Arm0::boot_with_options(code, sram, eeprom, keep_boot_ports, setup)` and `Arm0::boot_machine_with_options(m, keep_boot_ports)` in `crates/nord-lle/src/arm.rs`. `Arm0::boot` and `Arm0::boot_with` pass `false` unconditionally and do **not** read `NS4_LLE_BOOT_PORTS`, so golden worlds and tests remain independent of the process environment.
- Added `--keep-boot-ports` to `lle_engine_run` (`crates/nord-tools/src/bin/lle_engine_run/boot.rs`, `lle_engine_run.rs`), which reads `NS4_LLE_BOOT_PORTS` and rejects combining it with `--boot-log` (would double-deliver boot-recall words).
- Added `b"boot_ports"` to `FirmwareWorld::fingerprint_with_flags` (`crates/nord-lle/src/golden/fw.rs`) so opt-in pins cannot collide with default pins.

`Machine::install_dsp_ports()` only updates the fake comm table pointers for post-boot ticks and does not clear `m.bus.messages`, so captured boot-recall messages remain queued and drain into the DSP nodes on tick 1.

## 3. Boxxx layer A spectrum, level, and envelope vs local hardware clip

Renders: `C:/tmp/llesy-noarpA`, 6,000 ARM timer ticks at 24 kHz (`0.250 s` virtual time; `floor(6000 * 1,388,875 / 1,536,000)` = 5,425 DSP passes × 2 frames = 10,850 frames, 10,852 frames written at `43,402.34375 Hz`), note 43 velocity 100 at tick 1,500 (`0.0625 s`), off at tick 5,500 (`0.229 s`; 4,000-tick hold = `0.167 s`), `--volume 127 --synth-tap`.

| Clip | Dur | Peak (dBFS) | RMS (dBFS) | Peak Hz | `<60 Hz` share | `20-60` | `60-120` | `120-400` | `400-1.5k` | `1.5k-6k` | `6k-16k` | Env `+50 / +100 / +150 ms` | Tag |
|---|---|---|---|---|---|---|---|---|---|---|---|---|---|
| LLE blank-log (default) | 0.250 s | -39.79 | -49.92 | **2655.7 Hz** | **0.34%** | -27.2 | -22.8 | -17.3 | -12.0 | -5.9 | -3.4 | no decay peak | EMPIRICAL |
| **LLE `--keep-boot-ports`** | 0.250 s | **-44.54** | **-54.77** | **40.0 Hz** | **63.65%** | **-2.0** | **-7.3** | **-8.8** | **-13.4** | **-27.6** | **-72.4** | **-4.3 / -11.4 / -18.2 dB** | EMPIRICAL |
| HW Boxxx (raw, full mix) | 12.00 s | 0.00 | -17.90 | 50.2 Hz | 30.67% | -5.1 | -6.1 | -7.9 | -5.5 | -26.9 | -24.8 | -13.2 / -21.5 / -27.6 dB | EMPIRICAL |
| HW Boxxx (-7.6 dB norm) | 12.00 s | -7.60 | -25.50 | 50.2 Hz | 30.67% | -5.1 | -6.1 | -7.9 | -5.5 | -26.9 | -24.8 | -13.2 / -21.5 / -27.6 dB | EMPIRICAL |

Band values are relative to total FFT power in dB (Hanning window).

`tools/compare_core_lle.py` against `hw_boxxx_m76_16.wav` (16-bit conversion of `boxxx_C_hardware_minus7.6dB.wav`, `--lle-on 0.056 --f0 40.7`, 0.204 s overlap window at 48 kHz):

- Whole file: LLE - HW peak `-36.9 dB`, RMS `-29.4 dB`.
- Bands (`10 log10` power, LLE - HW): `sub` (20-100 Hz) `-17.2 dB` (`-55.2` vs `-38.0`), `low` (100-400 Hz) `-42.8 dB`, `mid` (400-2k Hz) `-38.8 dB`, `high` (2k-8k Hz) `-49.3 dB`, `air` (8k-16k Hz) `-56.3 dB`.
- Spectral shape (100 Hz - 8 kHz): mean `|d|` `17.1 dB`, tilt `-7.9 dB/oct`.
- Envelope (10 ms RMS dB): corr `0.250`, mean `|d|` `5.3 dB`.

The large `low`/`mid`/`high`/`air` gap and faster HW decay reflect that the **0.250 s layer-A-only FFT is not like-for-like with the 12 s full-mix hardware clip** (which includes electric piano, synth layers B and C, and the arpeggiator). Envelope correlation `0.250` and spectral-shape mean `|d|` `17.1 dB` are **weak agreement**. The defensible claim from this run is narrow: with `--keep-boot-ports`, layer A is **no longer broadband hiss** (`2,655.7 Hz` peak, `0.34%` below 60 Hz) and **now has sub content** (`40.0 Hz` peak, `63.65%` below 60 Hz in the 0.250 s windowed FFT).

## 4. Reproduce

```bash
CARGO_TARGET_DIR=target/ci1100 cargo +1.100.0 build --release -p nord-tools --bin lle_engine_run
# Default (no boot log, words dropped)
target/ci1100/release/lle_engine_run --dir C:/tmp/llesy-noarpA --ticks 100 --runs 1 --volume 127 --synth-tap --dump-msgs target/scratch/repro/msgs_no_log
# Opt-in live boot-recall capture (no --boot-log needed)
target/ci1100/release/lle_engine_run --dir C:/tmp/llesy-noarpA --ticks 6000 --runs 1 --note-on 1500:43:100 --note-off 5500:43 --keep-boot-ports --volume 127 --synth-tap --dump-msgs target/scratch/repro/msgs_keep_boot --wav target/scratch/repro/optin_keep_boot.wav
```

## Implications

- Live Rust `Arm0` boots can now capture all ~85k boot-recall DSP messages directly from `arm/eeprom.bin` via `NS4_LLE_BOOT_PORTS=1` / `--keep-boot-ports`, eliminating the need for a per-program Python `boot_log.jsonl` when investigating synth programs.
- Default paths and golden digests remain untouched because the flag defaults to off.

## Follow-ups

- Test `--keep-boot-ports` with layers B/C, piano, and `--master-clock` arpeggiator to compare full-mix Boxxx against the hardware clip.
- Decide whether `NS4_LLE_BOOT_PORTS` should become the default for `lle_engine_run` once golden digests are audited.
