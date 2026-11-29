---
# ns4-lle10
title: 'Golden render regression net: the real-time path equals the exact render'
status: completed
type: task
priority: normal
created_at: 2026-11-28T20:00:00Z
updated_at: 2026-11-28T22:30:00Z
parent: ns4-lle1
blocked_by:
    - ns4-lle8
---

## Context
The exact reference is the LLE offline render (ARM0 + SHARC emulation, `crates/nord-lle`). The speed tiers (uop, native, ARM superblocks), the threaded audio bus and the plugin live bridge must never change a sample, but nothing pinned the per-chip output or ran one scenario list across every combination.

## Higher Goal
The real-time audio matches the real keyboard: every fast or live path is provably the exact render, and a drift is caught by a digest, not by ear.

## Acceptance Criteria
- [x] Golden harness (`nord-lle/src/golden`, `lle_golden`): fixed scenarios (`idle`, `pno-key`, `org-key`, `fx-chain`; `sy-key`, `smp-key` pending PR 728), FNV digest per chip stream and host buffer with finite count and peak, pinned in a git-ignored file made by a documented command; the committed tests check the harness on synthetic chips; the firmware test prints a visible `SKIPPED` without `NS4_LLE_DIR` (a failure under `NS4_LLE_GOLDEN_REQUIRE=1`), fails when `NS4_LLE_DIR` is set but unusable, and fails on a mismatch; `--synthetic --write` refuses the default pin file
- [x] Tier equivalence: every ARM tier x SHARC tier the build offers, the recorded ARM stream on `AudioBus` and on `ThreadedBus` with 1..N threads, identical digests; the report lists what ran and what was skipped by feature; SHARC tiers that ran no uop step and ARM tiers whose host reports zero superblock entries fail as vacuous; ARM-tier equality is evidence only on real firmware (the scripted ARM of the synthetic world has no tiers)
- [x] Offline versus live: host MIDI through `LleBridge` and the offline engine give identical samples, equal per-chip ARM post streams and output digests (`Tap`); finite; the allocation check of the host side of the bridge is `nord-plugin/tests/lle_bridge.rs`
- [x] `docs/specs/lle-engine.md` section and evidence table, `docs/research/golden-audio.md`

## Out of Scope
SY and SMP scenarios (PR 728), the threaded bus inside `LleEngine`, in-block sample offsets, any claim about audio quality (every real chip stream is silent so far), allocation checks of the engine itself (offline oracle), engine-side core writes (SMP refill via `core_mut`) in the replays (follow-up with `smp-key`).

## Summary of Changes
`crates/nord-lle/src/golden/` (`digest`, `tap`, `pin`, `scenario`, `world`, `run`, `matrix`, `synth`, `fw`, `cli`, tests), `tier_fixtures` made public for the synthetic world, `crates/nord-tools/src/bin/lle_golden.rs`, `crates/nord-plugin/tests/lle_offline_live.rs`, spec section, research note, ROADMAP line. Review round: ARM `sb_enters` guard, allocation claim narrowed, per-chip post streams in the live test, `NS4_LLE_DIR` unusable fails, `--synthetic --write` guard, `EngineTiers::all()`; the bean id was `ns4-lle9`, which `ns4-lle9` (lle-gates) already held, so it is `ns4-lle10`.
