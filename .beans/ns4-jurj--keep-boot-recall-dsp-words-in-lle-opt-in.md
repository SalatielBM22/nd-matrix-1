---
# ns4-jurj
title: Keep boot-recall DSP words in LLE (opt-in)
status: completed
type: task
priority: normal
created_at: 2026-12-20T23:39:52Z
updated_at: 2026-12-20T23:46:00Z
---

## Context
The ARM sends synth cutoff/envelope words to the DSP during boot recall (0xC011BA3C -> 0xC011BD60..84 -> 0xC0017088), but Arm0::boot_with never calls SysBus::capture_real_ports() before boot_system(), so the boot-recall words are dropped before Arm0::from_booted installs the fake DSP ports.

## Higher Goal
Make the LLE oracle keep the firmware's boot-recall DSP words (opt-in, default unchanged) so synth layers such as Boxxx layer A render with their firmware cutoff and envelope words instead of broadband hiss.

## Acceptance Criteria
- [x] Reproduce dropped boot-recall words on main (default path drops real-port writes during boot).
- [x] Add opt-in NS4_LLE_BOOT_PORTS=1 / --keep-boot-ports (default off, no default audio change) with a failing-first unit test proving recalled words reach the SHARC DSP port log.
- [x] Report Boxxx layer A below-60 Hz share and peak frequency with and without the opt-in.
- [x] Compare the LLE render with the local hardware Boxxx clip (level, spectrum by band, envelope).
- [x] Write docs/research/lle-boot-recall-ports.md, update docs/specs/lle-engine.md, docs/ROADMAP.md, and reserve decision D354 (renumber on merge).

## Out of Scope
- Changing default audio output or existing golden digests.
- Real-time speed / performance optimizations.
- Native synth core changes.

## Summary of Changes
- Added `crates/nord-lle/src/boot_ports.rs` (`NS4_LLE_BOOT_PORTS`, `parse_env`, `enabled`) and unit tests proving the default drops real-port writes and opt-in keeps them.
- Added `Arm0::boot_with_options(code, sram, eeprom, keep_boot_ports, setup)` in `crates/nord-lle/src/arm.rs`.
- Added `--keep-boot-ports` in `crates/nord-tools/src/bin/lle_engine_run/boot.rs` and `lle_engine_run.rs`.
- Verified on `C:/tmp/llesy-noarpA`: default drops all boot-recall words (blank log renders 2,655.7 Hz peak, 0.34% below 60 Hz); `--keep-boot-ports` delivers `0xe02e9=0xdc000000` and `0xe02f5=0x3f152a55` to `pno2` (40.0 Hz peak, 63.65% below 60 Hz); default digest unchanged (`ebe73d3f036880b9`).
- Compared with local hardware Boxxx clip (`boxxx_C_hardware_minus7.6dB.wav`) via band/envelope analysis and `tools/compare_core_lle.py`.
- Documented in `docs/research/lle-boot-recall-ports.md`, `docs/specs/lle-engine.md`, `docs/ROADMAP.md`, and `docs/DECISIONS.md` (D354, renumber on merge).
