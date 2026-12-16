---
# ns4-ygix
title: B3 Leslie in live PNO core 1 chain (OQ42)
status: completed
type: task
created_at: 2026-12-11T17:47:03Z
updated_at: 2026-12-11T18:20:00Z
parent: ns4-trkb
---

## Context
Audio-remaining row 9 / OQ42: B3 Leslie 0x1256AD in the live PNO core 1 chain and the SHARC+ FIR Accelerator (DM 0x310C3000) / ring history + ARM routing / fx1 pass-106 stop.

## Higher Goal
Audio 1:1 with Nord Stage 4 OS v1.66 hardware through the ARM + SHARC LLE.

## Acceptance Criteria
- [x] Verify SHARC+ FIR Accelerator (0x310C3000) TCBs, pass preamble 0x121100..0x1211E0, and cabinet routine 0x1237F8 alignment
- [x] Identify ARM functions for pass-211 rotary routing batch, [part+0xC8]/amp type 7, and stage pool slots
- [x] Diagnose fx1 pass-106 stop on B3 Chords n Solo
- [x] Run B3 through live PNO1 chain with FIR/ring inputs and compare to hardware clip (tools/compare_core_lle.py convention)
- [x] Compare native B3 (B3Wheels, Leslie opt-in) vs working LLE chain across the 26 organ programs
- [x] Update docs, specs, D304 placeholder, and tests; do not touch fw_leslie*, b3_bass_fw, farfisa_fw, Vox default, or FX defaults

## Out of Scope
Part B (Vox residual / FX core 2), native default flips, commits/pushes without owner instruction.

## Summary of Changes
- Added opt-in `crates/nord-sharc/src/core/periph/fir_accel.rs` (`--fir-accel` in `sharc-sys`, `NS4_LLE_FIR_ACCEL=1` in `crates/nord-lle/src/load/mod.rs`, default off) modelling `FIR0_CTL1` (`0x310C_3000`), `FIR0_DMASTAT` (`0x310C_3004`), and `FIR0_CHNPTR` (`0x310C_3070`) with 4-channel circular TCB execution and `INIDX`/`OUTIDX` save-back.
- Verified exact 402-tap alignment (`370` HW `FIR0` taps + `32` SW `0x1237F8` taps), ARM pool-slot boot read skip (`0xC02281F0` `Hook::ZeroR5`), pass-211 routing setter (`0xC0230CC8`), and `fx1` driving host with `CORE_ALIAS`+`STRIP_TX`.
- Measured `B3 Chords n Solo`, `B3 Old Forest`, Part A `organ_b3` clip (`bril +0.7 dB`, stereo width `0.277` vs `0.271`), and the 26-program `pno1` organ census in `docs/research/b3-leslie-fir-accel.md`; updated `docs/specs/{sharc-core,lle-engine}.md`, `docs/DECISIONS.md` (`D304`), `docs/OPEN-QUESTIONS.md`, `docs/research/audio-remaining.md`, `docs/ROADMAP.md`, and `docs/README.md`.
