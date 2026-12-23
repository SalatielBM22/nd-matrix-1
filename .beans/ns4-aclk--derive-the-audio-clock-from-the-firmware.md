---
# ns4-aclk
title: 'Derive the audio clock from the firmware writes instead of assuming it'
status: in-progress
type: task
priority: normal
created_at: 2026-11-28T19:30:00Z
updated_at: 2026-12-23T00:00:00Z
parent: ns4-lle1
---

## Context
The SHARC pass budget (46.08 us per pass = 2 frames at 43,402.34 Hz) was tagged ASSUMED in `org-system-run.md` and `runner/system.rs` and drives every real-time number of the LLE epic. The firmware writes that fix the clocks (PLL, CGU, SPORT) had not been read together, the crystal is not in the repository, and six literals of the rate lived in five crates.

## Higher Goal
No ASSUMED tag is left on a constant the LLE output depends on where firmware or a public datasheet can settle it (epic `ns4-lle1`), so the real-time budgets are claims about the hardware.

## Acceptance Criteria
- [x] The PLL, CGU, SPORT and ARM clock constants of OS v1.66 and v1.68 are listed with their source and tag ([audio-clock](../docs/research/audio-clock.md))
- [x] The sample rate and the SHARC core clocks are computed from them with public datasheet formulas (ADSP-2148x datasheet Rev. B, EE-290), each source stated
- [x] The result is compared with 43,402.34 Hz, 2 frames per pass, 46.08 us and the core timer count; consumers listed
- [x] One tested module holds the derived constants and formulas (`crates/nord-sharc/src/audio_clock.rs`); `system.rs`, `uop_report/model.rs`, the `nord-tools` bench tools and the `jit_diff` benchmarks read it, behaviour identical
- [x] `tools/audio_clock.py` recomputes the firmware-derived inputs from the unpacked images (`python tools/audio_clock.py arm|pll|cgu|chain`)
- [x] Decision D266 recorded (Context, Decision, Why, Alternatives, Impact, Status)
- [ ] SPI1 users read (OQ45 b), then the ASSUMED tag of `MASTER_HALF_HZ` / `CLKIN` 22.222 MHz retired (OQ45 a, c). 2026-12-23: done and removed from this box: `PLLD = 2`, `INDIV = 0` are VERIFIED (`PLL2148X_PLLD`, [audio-clock](../docs/research/audio-clock.md) s3); the DAI/SRU start-up set-up is decoded with no PCG ([sharc-sru-routes](../docs/research/sharc-sru-routes.md))

## Out of Scope
Measuring the oscillator on a board, resampling to the host rate (`ns4-lla8`), changing any engine constant in `nord-core`, the 48 kHz WAV header defaults of the `sharc-*` tools.

## Summary of Changes
New `crates/nord-sharc/src/audio_clock.rs` (10 tests), `tools/audio_clock.py` (9 tests), `docs/research/audio-clock.md`, D266, OQ45, `docs/specs/sharc-core.md` s11. Consumers rewired without a change of value: `runner/system.rs`, `uop_report/model.rs`, `lle_sharc_bench`, `lle_sharc_bus`, `lle_engine_run`, `sharc-sys`, `sharc-fxlive`, `leslie_probe`; the two ignored `jit_diff` benchmarks now use 2.949 ms for 128 frames instead of the 2.667 ms of 48 kHz.
