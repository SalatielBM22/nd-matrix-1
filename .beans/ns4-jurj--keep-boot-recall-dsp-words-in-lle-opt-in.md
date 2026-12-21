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
- [x] Write docs/research/lle-boot-recall-ports.md, update docs/specs/lle-engine.md, docs/ROADMAP.md, and reserve decision D352 (renumber on merge).

## Out of Scope
- Changing default audio output or existing golden digests.
- Real-time speed / performance optimizations.
- Native synth core changes.

## Summary of Changes
- Added `crates/nord-lle/src/boot_ports.rs` (`NS4_LLE_BOOT_PORTS`, strict `parse_env` accepting `1`/`true`/`yes`, `enabled`) and unit tests exercising `Arm0::boot_machine_with_options` (default drops real-port writes, opt-in keeps them, `arm.rs` never reads the env var).
- Added `Arm0::boot_with_options` and `Arm0::boot_machine_with_options` in `crates/nord-lle/src/arm.rs`; `Arm0::boot` / `Arm0::boot_with` pass `false` unconditionally.
- Added `--keep-boot-ports` and `resolve_keep_boot_ports` (rejects `--boot-log` combination) in `crates/nord-tools/src/bin/lle_engine_run/boot.rs` and `lle_engine_run.rs`.
- Added `b"boot_ports"` to `FirmwareWorld::fingerprint_with_flags` in `crates/nord-lle/src/golden/fw.rs`.
- Verified on `C:/tmp/llesy-noarpA`: default drops all boot-recall words (blank log renders 2,655.7 Hz peak, 0.34% below 60 Hz); `--keep-boot-ports` delivers `0xe02e9=0xdc000000` and `0xe02f5=0x3f152a55` to `pno2` (no longer broadband: 40.0 Hz peak, 63.65% below 60 Hz); default digest unchanged (`ebe73d3f036880b9`).
- Compared with local hardware Boxxx clip (`boxxx_C_hardware_minus7.6dB.wav`, 12 s full mix — not like-for-like; weak agreement: envelope corr `0.250`, shape mean `|d|` `17.1 dB`).
- Documented in `docs/research/lle-boot-recall-ports.md`, `docs/specs/lle-engine.md` (EMPIRICAL), `docs/ROADMAP.md`, and `docs/DECISIONS.md` (D352, renumber on merge).
