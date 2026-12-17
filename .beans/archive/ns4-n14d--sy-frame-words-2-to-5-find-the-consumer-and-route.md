---
# ns4-n14d
title: 'SY frame words 2 to 5: find the consumer and route the layer pairs in the LLE bus'
status: completed
type: task
priority: normal
created_at: 2026-12-08T00:02:53Z
updated_at: 2026-12-08T15:07:27Z
---

**Context**
D301 / docs/research/sample-sy-slots.md: SAMPLE layers on B or C write SY frame words 2 and 4; SyNode (runner/audio_bus_sy.rs) taps layer A only, so 14 programs have no sample on A and 53 more lose their B/C samples in the LLE audio.

**Higher Goal**
LLE audio parity for SAMPLE programs.

**Acceptance Criteria**
- [x] Identify what consumes the SY output frame (the DMA that sends it, the FX or mix input) and how words 2 to 5 reach the layer chains
- [x] Opt-in route of the layer pairs in lle_system, test, no default change

**Out of Scope**
Default flips without the owner's OK.

**Summary of Changes**
- Identified SY1SY2 TX DMA (`SY/core1_sram.bin` `0x1C0F68..0x1C1090`: 6 SPORT TX channels `DM(0x443)`/`0x447`/`0xC43`/`0xC47`/`0xC4B`/`0xC4F` sending 40-word slices of `0x932CA`/`0x933BA`; SPORT0A `DM(0x443)` carries words 0..5 for layers A/B/C) and FX Core 1 consumer (`FX/core1_sram.bin` `0x121394..0x121694`: strip offsets `+0x00/+0x08/+0x10` summed into `DM(0xC0458/0xC0460/0xC0468)` for synth rows 17..19).
- Added opt-in per-layer tapping and routing (`SyModel::tap_layers`, `AudioBus::add_port_route`/`PortRoute`, `SyNode` ports `SY_LAYER_B_PORT`/`SY_LAYER_C_PORT`, `CoreNode` ports `LAYER_B_FX_PORT`/`LAYER_C_FX_PORT`, `lle_system::enable_sy_layer_routes` / `NS4_LLE_SY_LAYERS=1`, default off) with unit tests.
- Updated `docs/specs/lle-engine.md` and `docs/research/sample-sy-slots.md`.
