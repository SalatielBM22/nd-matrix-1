---
# ns4-lle4
title: 'Live SPORT/audio DMA bus (ORG/PNO/SY/SMP to FX) and SDRAM window'
status: in-progress
type: task
priority: normal
created_at: 2026-11-23T21:40:00Z
updated_at: 2026-12-23T00:00:00Z
parent: ns4-lle1
---

## Context
Currently each DSP chip's audio is captured individually (`--tap` / `--wav` hand-over in `sharc-sys`, `sharc-live`, `sharc-fxlive`). `SPORT` / DAI audio DMA are unmodelled (`docs/specs/sharc-core.md` §6–§8), `FX Core2` falls off its poll loop after 1 pass (`docs/research/pno-jit-arm-profile.md`), and external SDRAM (`0x20xxxxxx`) delay/reverb mapping is still open.

## Gate 1 outcome (2026-11-24)
`ns4-lle3` measured NO-GO for real-time pure-LLE SHARC (slowest core x7.0 to x8.0 over budget; `docs/research/sharc-lle-realtime.md`). This task therefore targets **correct, slower-than-real-time multi-chip LLE** (offline render, null tests against HLE, oracle for Exact mode) and is the base of a **hybrid** (LLE only for cores that fit, Rust HLE for the rest). It must not assume real-time execution.

## Higher Goal
Audio flows live from the tone-generating SHARC chips (`ORG`, `PNO`, `SY1SY2`, `SMP`) through `FX Core1/Core2` (including delay and reverb in external SDRAM) to the final stereo DAC output buffer without WAV hand-overs.

## Acceptance Criteria
- [x] Map and model the external SDRAM window (`0x20xxxxxx`) required by delay and reverb lines (`ns4-8aoy`)
- [x] Fix `FX Core2` poll-loop continuation so both FX cores run continuously across arbitrary pass counts
- [x] Model the inter-chip `SPORT` / audio DMA bus transferring live stereo/multi-bus frames from `ORG`, `PNO`, `SY1SY2`, and `SMP` into `FX Core1/Core2` and out to a host stereo buffer
- [ ] Close remaining blocking peripheral gaps from `ns4-36hw` (`0x28xxxxxx` core aliases, `SIMD + LW` if hit in live audio) (not hit by any run, including the 2026-11-28 ones; the one new lead is FX Core2's DMA-view output pointer `0x0A0B00C8`)
- [x] Unit tests verifying synthetic multi-chip DMA/SDRAM transfer end-to-end

### Live audio (2026-11-28, [lle4-live-audio](../docs/research/lle4-live-audio.md))
- [x] Find why no ARM message reaches comm 3 (SY): the boot's 290 SY words are written to the real EMIFA ports that `Arm0` does not capture; after the boot no program or key addresses SY. Engine fed with the recorded boot stream (`load::BootLogArm`): `(3,0)` 0 to 290, `counted` 912 to 0
- [x] Drive ORG core 1 with its own start-up (`org1` preset: mailbox `DM(0xB00E1)`, poll loop `0x125DF3`, Core1 gates; 20 of 20 passes idle, 4,265 steps; engine slot `org1`)
- [x] A key through ARM0, PNO core 1 and the FX Core1 to the host buffer is non-silent and deterministic (two runs: equal digest and bit-identical buffers; per-bus peak/RMS in the note). Firmware-gated test `crates/nord-lle/tests/live_audio.rs` (skips with a message without `NS4_LLE_DIR`). Needs the volume event (`DM(0xB6518)` is 0 until the ARM writes it) and a program with an effect enabled
- [ ] SY1SY2 voices produce audio from the library the firmware loads itself (OQ49). 2026-12-23: done with a harness-bound `.nsmp4` (`--sample`) ([lle-fx-routing](../docs/research/lle-fx-routing.md) s3, [sy-pitch-sport3](../docs/research/sy-pitch-sport3.md) s8)
- [ ] SMP piano voices produce audio from the library the firmware loads itself, at a checked level and pitch (`ns4-z0mb`, OQ49). 2026-12-23: non-zero but very low with a harness-bound `.npno` (`--library`; Studio Grand host RMS 0.000024, [lle-fx-routing](../docs/research/lle-fx-routing.md) s3)
- [x] FX Core2 produces output: after a MIDI Program Change (`--pc`), peak 0.1986 ([lle-fx-routing](../docs/research/lle-fx-routing.md) s7, PR #1142); zero without one
- [x] `nord-arm` captures the real EMIFA ports so the recorded boot log is not needed (D265 follow-up): opt-in `--keep-boot-ports` / `NS4_LLE_BOOT_PORTS` (D352)
- [ ] Frame exchange inside the threaded scheduler: the deterministic threaded bus exists (`ns4-thbs`, `runner/threaded_bus/`) but is not wired into `LleEngine`

### Firmware routing (2026-12-22, D482, [lle-fx-routing](../docs/research/lle-fx-routing.md))
- [x] Opt-in routing of the tone chips into FX Core1/Core2 from the DMA descriptors; default digests unchanged
- [x] PNO core 2 audio (organ and synth programs) reaches the host through FX Core1
- [x] ORG core 1 / core 2 and FX Core2 carry audio (44 held notes: ORG core 1 peak 0.648, core 2 0.624; FX Core2 after a program change; [lle-fx-routing](../docs/research/lle-fx-routing.md) s3, s7)
- [x] SY sample voices and SMP piano voices routed from evidence, opt-in `--fx-routing firmware` ([lle-fx-routing](../docs/research/lle-fx-routing.md) s5, s6; D1106)

## Out of Scope
ARM0 host integration (`ns4-lle5`); GUI/plugin integration (`ns4-lle7`).

## Summary of Changes
- **FX Core2 poll loop:** the stall was the missing Core1 hand-over counter, not a Core2 defect. `FxDrive` (`runner/fx_run.rs`) presents the counter and the ping selector before every pass; it is a field of `PassJob` (`pass_sched`), used by `fx_live_run`, the scheduler, `lle_sharc_bench` and the bus. Presets `fx1`, `fx2` (`live_presets.rs`). Real images: both FX cores 316 passes idle, 3 370 / 3 220 steps per pass; before: `sharc-sys` FX Core2 pass 1 hit the 200 000-step cap. `lle_sharc_bench` also reads flat ARM load scripts now (`msg::parse_msg_text`).
- **Delay window:** `0x20xxxxxx` loader addresses are the data window `0x0800_0000..0x0804_0000` (`loader = 0x2000_0000 + 4 * (w - 0x0800_0000)`, VERIFIED on both FX zero blocks, 409 600 B = 5 lines of 0x5000 words); dense store `core/sdram.rs` with counters; reverb type 0 run unchanged (null -129.2354 dB vs `FwReverb`, 102 000 reads / 112 016 writes). [sharc-sdram-window](../docs/research/sharc-sdram-window.md).
- **Audio bus:** `runner/audio_bus.rs` (FIFOs, routes with gains, host buffer, one tick per hop), `audio_bus_node.rs` (`CoreNode`, `OutTap`: ORG/PNO lane, FX block/pointer), `audio_bus_sy.rs` (`SyNode` for SY1SY2/SMP), `lle_system.rs` + binary `lle_sharc_bus`. FX Core1 behind the bus is byte identical to `sharc-fxlive` on a real image; ORG Core2 -> FX1 -> FX2 -> host ran 400 ticks idle (silent: no key/effect messages captured). Topology is ASSUMED caller data. [sharc-audio-bus](../docs/research/sharc-audio-bus.md), D247, spec s10.
- **Live audio 2026-11-28:** `load/` (`parse_boot_log`, `BootLogArm`, `master_volume_message`, slot `org1`, `default_routes` taps FX1 to the host), `live_presets.rs` (`org1_preset`), `crates/nord-lle/tests/live_audio.rs`, [lle4-live-audio](../docs/research/lle4-live-audio.md), D265, spec `lle-engine.md`. First non-silent LLE render: organ key to host peak 0.014963, rms 0.006065 (PNO core 1 peak 0.099016); all other chips exact zero. Not done: see the unticked criteria above.
- **Earlier, not done:** `ns4-36hw` gaps (not hit by any run, left unticked); real PNO/SY/SMP image runs through the bus and real tone audio through installed FX chains (need ARM key/effect messages); frame exchange inside the threaded scheduler; real time (Gate 1 NO-GO).

## Coverage follow-up: all five chips in the scheduler and the benchmark (2026-11-28)

### Context
The 300-pass benchmark (`lle_sharc_bench`, `pass_sched`) ran ORG Core2 under load but PNO Core1/Core2 and FX on idle-state images, and could not run SY1SY2 or SMP at all (no poll loop, `Not measured` table of `docs/research/sharc-lle-realtime.md`).

### Higher Goal
Gate 1b and the hybrid verdict need a per-core cost for every chip driven the way the real ARM drives it.

### Acceptance Criteria
- [x] PNO Core2 loaded pass from a real ARM0 run (`tools/lle_core_scripts.py`, boot 18,507 + load 912 messages, key held adds none): 6,378 steps per pass against 4,266 idle, deterministic (`crates/nord-lle/tests/isr_chips.rs`)
- [x] FX Core1/Core2: already on main (`fx1`, `fx2`, `FxDrive`); scripts generated, 3,370 / 3,220 steps per pass with or without them
- [ ] ORG Core1 (2026-12-23: PR #717 is merged and `lle_sharc_bench` resolves `org1` through `runner/live_presets.rs`; only the bench run from main is left): script generated (13,510 messages); its `org1` preset is PR #717 and is not duplicated here. Measured with #717 merged into a scratch tree: 6,377 steps per pass loaded, x9.7. Tick this when #717 has merged and `lle_sharc_bench --core ORGc1=...,org1,SCRIPT` runs from main
- [x] SY1SY2 and SMP as interrupt-driven job types in `pass_sched` (`PassJob::isr`, `IsrDrive`, `IsrStats`); 9,460 and 2,636 steps per pass with the real ARM messages
- [x] Deterministic synthetic tests (`pass_sched/isr_job_tests.rs`) and firmware-gated tests: two runs bit-identical, finite, non-silent where the chip has a voice (SY sine voice peak 0.4546, SMP synthetic piano page peak 0.1135), silent without one
- [x] Specs and the research note updated (`docs/specs/lle-engine.md`, `docs/research/sharc-lle-realtime.md`)

### Out of Scope
The `org1` preset (PR #717), AOT or uop tiers on the loaded passes, SY and SMP voices started by the real ARM (the sample and piano library is read through storage `Arm0` does not model), `crates/nord-tools/src/bin/lle_gates*` (PR #706).

### Summary of Changes
`runner/pass_sched/isr.rs` (`IsrDrive`, `IsrStats`) and the `isr` field of `PassJob`; `lle_sharc_bench` accepts the `sy` and `smp` presets and prints an `isr` line per such core; `tools/lle_core_scripts.py` with `tools/tests/test_lle_core_scripts.py`; `crates/nord-lle/tests/isr_chips.rs`. Measured (interpreter, loaded host): PNO Core1 x14.6, PNO Core2 x9.4, ORG Core2 x9.5, FX x3.9 / x3.4, SY1SY2 x6.3, SMP x2.9, 50.0 budget periods for the seven cores, 59.7 with ORG Core1. No firmware, script or boot-log bytes are committed (D20, D128).

## Update 2026-12-21 (D455)

`lle_engine_run --fx-reverb off|0..=11` runs a firmware-installed reverb in FX Core1 on the organ key, opt-in, with a dry reference ([lle-engine-fx-effect](../docs/research/lle-engine-fx-effect.md), `crates/nord-lle/tests/fx_effect.rs`). The bean stays in progress: real tone-chip wiring, FX Core2, piano, synth and sample paths.

## 2026-12-23
Still open: the `ns4-36hw` peripheral gaps (D373 added opt-in core-alias window reads), and the frame exchange inside the threaded scheduler (`runner/threaded_bus/` is used by the golden harness, not by `LleEngine`). The "Summary of Changes" text above about silent SY, SMP and FX Core2 is from November and is superseded by the ticks.
