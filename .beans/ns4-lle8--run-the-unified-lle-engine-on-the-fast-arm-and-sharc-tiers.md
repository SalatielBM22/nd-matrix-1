---
# ns4-lle8
title: 'Run the unified LLE engine on the fast ARM and SHARC tiers (EngineTiers)'
status: completed
type: task
priority: normal
created_at: 2026-11-28T17:00:00Z
updated_at: 2026-11-28T18:30:00Z
parent: ns4-lle1
---

## Context
`nord-lle` (`ns4-lle5`) ran ARM0 on the predecode interpreter and every SHARC node on `Core::step`. The ARM0 superblock tiers (`nord-arm` `machine/sb`, `ns4-arm-sb`) and the SHARC uop engine (`nord-sharc` `core/uop`, D260) exist behind switches nothing in the engine used.

## Higher Goal
Real-time bit-exact LLE of ARM0 and the SHARC cores: the engine must be able to run on the fast tiers with the exactness shown through the whole-engine digest, and expose what the gates need to measure.

## Acceptance Criteria
- [x] `EngineTiers` option (default = today's behaviour, byte-identical digest): ARM0 on superblocks (`run_sb_full`, `sb-native` when built), SHARC nodes on `Core::enable_uop` (`uop-native` when built); a native tier without its feature is an error, not a silent fallback
- [x] Determinism tests: for FakeArm scripts and synthetic DSP images `LleEngine::digest()` and the host buffer are identical across all tier combinations over many ticks, across mid-run tier switches, a DSP code write between ticks and an ARM store into its own code page; the real-boot comparison skips cleanly without images (`NS4_LLE_DIR`)
- [x] Options in `lle_engine_run` (`--arm-tier`, `--sharc-tier`, `--warmup`, `--telemetry`, `--check-baseline`) and engine telemetry (`LleTierTelemetry`: per-tick ARM time, per-pass SHARC time p50/p99/max, `steps_uop` against `steps_core_step`)
- [x] `docs/specs/lle-engine.md` tiers section

## Out of Scope
Real-firmware speed or exactness numbers (no images in the session that wrote this), the seam inside `Machine::run` (W4-SEAM), SY and SMP nodes on the uop engine (their pass is `SyModel::pass`), audio bus and routing files (`lle4-audio`).

## Follow-up (review of #712, merged)
- [x] Lockstep `Core::state_mismatch` tests per node per tick, fixture with flag and MR consumers
- [x] Pinned golden digest of the FakeArm DSP world
- [x] Real `Arm0` messages into tiered DSP nodes under every tier combination
- [x] Telemetry without a lock or a growing Vec (fixed log histogram, atomics)
- [x] `lle_engine_run.rs` split (`lle_engine_run/{tiers,tests,tier_tests}.rs`)
- [x] `sb-native` and `uop-native` forwarded in `nord-tools`; `native_active` for SHARC; `--no-arm` and `--check-baseline` say what they compared; boot-not-tiered note; ARM tier counters banked
- [x] Review of #721: conflict with main (`FRAME_RATE_HZ`), `tier_lockstep_tests.rs` split out, the lockstep checks that the fast tier really ran, JSON schema 2, a multi-thread `Series` test, the torn-read note
- [ ] Open, by decision: `wrap_tiered` duplication and `Send` (TECH_DEBT TD-26), the real-firmware comparison (no images in the sessions so far); the bean stays `completed` for the engine work and lists these as open

## Summary of Changes
`crates/nord-lle`: `tiers`, `arm_tier` (the `run_idle_skip` schedule over `run_sb_full`, flush after probes and the timer interrupt), `node` (`TierNode`, `NodeHandle`: switch and time a node between passes), `tier_chips`, `telemetry`, `engine_tiers`, synthetic fixtures and tests; `ArmHost::{set_tier, tier, tier_stats}`; `lle_engine_run` options and JSON report; spec section Tiers.
