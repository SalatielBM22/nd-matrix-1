---
# ns4-qers
title: Honor NS4_LLE_SY_LAYERS in golden replay and fingerprint
status: completed
type: task
created_at: 2026-12-20T18:52:10Z
updated_at: 2026-12-20T19:08:00Z
---

## Context

In `crates/nord-lle/src/golden/`, `run_engine` calls `LleEngine::new` which honors `NS4_LLE_SY_LAYERS=1`, while `replay()` constructs `AudioBus` and `ThreadedBus` without enabling SY layer B/C port routes, and `FirmwareWorld::fingerprint` omits the flag.

## Higher Goal

Make Sample layers B and C audible and consistent across engine and matrix bus replays in the LLE golden harness without changing default audio or the native core.

## Acceptance Criteria

- [x] Reproduce before/after on a layer B/C SAMPLE program in `lle_golden --matrix`.
- [x] `ThreadedBus` supports auxiliary `PortRoute` (`from_port`).
- [x] `golden/run.rs::replay` honors `NS4_LLE_SY_LAYERS` for both `AudioBus` and `ThreadedBus`.
- [x] `golden/fw.rs::fingerprint` includes `NS4_LLE_SY_LAYERS`.
- [x] Unit tests added for `ThreadedBus` port routes, `replay_with_sy_layers`, and `fingerprint_with_sy_layers`.
- [x] Decision (D350, renumber on merge), spec (`docs/specs/lle-engine.md`), and research note (`docs/research/lle-sy-layers-measured.md`) updated.

## Out of Scope

Changing default audio, flipping `NS4_LLE_SY_LAYERS` default, or modifying the native core.

## Summary of Changes

- `crates/nord-sharc/src/runner/threaded_bus/{plan,exchange,mod,run}.rs`: added `from_port: Option<u32>` on `Edge`, `port_outputs` on `NodeSlot`, `build_with_port_routes`, `push_edge`, `ThreadedBus::new_with_port_routes`, and unit test `threaded_bus_routes_auxiliary_output_ports_to_node_ports`.
- `crates/nord-lle/src/golden/run.rs`: extracted `replay_with_sy_layers` (called by `replay` with `sy_layers_enabled()`) enabling SY layer B/C routes on both `AudioBus` and `ThreadedBus`, plus unit test `replay_routes_sy_layer_b_and_c_to_fx1_when_enabled`.
- `crates/nord-lle/src/golden/fw.rs`: extracted `fingerprint_with_sy_layers` (called by `World::fingerprint` with `sy_layers_enabled()`) appending `b"sy layers"` when enabled, plus unit test `sy_layers_changes_the_firmware_fingerprint`.
- `docs/DECISIONS.md` (D350, renumber on merge), `docs/specs/lle-engine.md`, `docs/research/lle-sy-layers-measured.md`.
