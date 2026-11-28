# Golden audio: the fast and live paths equal the exact render

- **Checked:** 2026-11-28
- **Sources:** `crates/nord-lle/src/golden/` (harness), `crates/nord-lle/src/{engine,engine_tiers,tiers,tier_tests,tier_arm_tests,tier_cross_tests,tier_lockstep_tests}.rs` (engine, tiers, the existing synthetic tier tests and the real-boot tier test of PR 721), `crates/nord-sharc/src/runner/{audio_bus,threaded_bus/}` (buses), `crates/nord-plugin/src/lle_bridge/` and `tests/lle_bridge.rs` (live bridge, counting allocator), [lle-engine spec](../specs/lle-engine.md), [threaded-bus](threaded-bus.md), [lle-engine-run](lle-engine-run.md); local OS v1.66 update unpacked into git-ignored `.reference/` and `target/fw_unpacked/` (never committed, D20, D128).
- **Question:** how do we show, with a command that runs on every machine and one that runs where firmware exists, that no speed tier, bus or live path changes a sample of the exact render?

## 1. Method

The reference is the engine on the baseline tiers (interpreter on both sides, single-thread `AudioBus`). `Tap` wraps every chip as a `BusNode`, so the digest of each chip output, the host buffer and `LleEngine::digest()` (ARM state hash, routing counters, registers and data window of every core) come from one run. Digest = FNV-1a 64 over sample bits plus frames, non-finite count, peak, first non-zero frame.

| Check | How | Needs firmware |
|---|---|---|
| Pin | digests of each scenario equal the pin file | yes (pin made from the same images) |
| Tiers | engine rerun on every ARM tier x SHARC tier the build offers, digests equal the baseline run of the same process. Synthetic: SHARC tiers only (the scripted ARM has no tiers, the row says so); ARM tiers need firmware | no pin; firmware for ARM tiers |
| Buses | the ARM messages each chip accepted are recorded (`Tap::post`), then replayed from inside each node's pass (`Replay`) on `AudioBus` and on `ThreadedBus` with 1..=N threads | same |
| Live | host MIDI through `LleBridge` (ring, offsets, drain) and the same events applied offline give identical host buffers and engine digests | no (synthetic engine) |

Scenarios (`golden/scenario.rs`): `idle`, `pno-key`, `org-key`, `fx-chain` run today; `sy-key`, `smp-key` print `PENDING` until SY and SMP are driven (PR 728). A scenario fixes the loaded chips and the notes; which chip sounds is the firmware's decision, so each stream is labelled `silent` or `driven` next to its digest.

## 2. Commands

```bash
# harness logic, no firmware (this is what CI runs)
cargo test -p nord-lle golden
cargo run -p nord-tools --bin lle_golden -- --synthetic --matrix
cargo test -p nord-plugin --test lle_offline_live

# with firmware (images in the layout of crates/nord-lle/src/load.rs)
export NS4_LLE_DIR=.reference/lle166
cargo run --release -p nord-tools --bin lle_golden -- --dir $NS4_LLE_DIR --ticks 400 --write    # (re)pin
cargo run --release -p nord-tools --bin lle_golden -- --dir $NS4_LLE_DIR --ticks 400 --check    # compare
cargo run --release -p nord-tools --bin lle_golden -- --dir $NS4_LLE_DIR --ticks 400 --matrix   # tiers, buses
cargo test --release -p nord-lle golden::fw_tests -- --nocapture       # same checks as tests
# native tiers: add --features nord-lle/sb-native,nord-lle/uop-native to the cargo run / test
```

Pin file: `.reference/golden/lle-golden.txt` (git-ignored; `NS4_LLE_GOLDEN` overrides). Test knobs: `NS4_LLE_TICKS` (default 400), `NS4_LLE_THREADS` (default 4), `NS4_LLE_GOLDEN_REQUIRE=1` (a missing pin fails instead of skipping). Without `NS4_LLE_DIR` the firmware tests print `SKIPPED: NS4_LLE_DIR is not set (no firmware images), golden digests not checked`.

Making the images (v1.66, run 2026-11-28; the `.exe` offset and fingerprint are in [os-update-input](os-update-input.md)): unzip the update into its own empty directory, cut the 4,037,080 byte container at `0x79CB30` (fnv1a64 `5fd75f195e3671be`, reproduced), `ns4 inspect <container> --verify --unpack target/fw_unpacked` (all six segment checksums OK), `python tools/ns4_dsp_images.py target/fw_unpacked/bank0_CODE.bin --out DIR/img`, `python tools/ns4_dsp_ldr.py DIR/img/dsp_image_N_NAME.bin --sram DIR/NAME` for FX, PNO, ORG; copy `bank0_CODE.bin`, `bank0_SRAM.bin` into `DIR/arm/`. `ns4_dsp_ldr.py` rejects the SY1SY2 and SMP images ("not a loader stream"), so those two slots stay empty.

## 3. When a pin may change

| Change | Legitimate? |
|---|---|
| Another firmware (the `images` line differs; `diff` names it first) | yes, regenerate |
| A deliberate change of the exact render (a new chip driven, an ARM or SHARC model fix, a new routing), with its spec update and the reason in the PR | yes, regenerate in the same PR and say which streams moved |
| Another run length or scenario | new key (`name@ticks`), old pins stay |
| A speed tier, a bus, a thread count, a feature flag, a refactor of a fast path | **never.** The matrix needs no pin: a row that differs from the baseline run is a bug in that tier. Do not regenerate |
| A pin mismatch with the same images and no change to the exact path | regression: find it, do not regenerate |

## 4. Results

**Synthetic world** (committed tests, any machine): all four runnable scenarios, 160 ticks: every tier row and the `AudioBus` and 1, 2, 3 and 4 thread `ThreadedBus` replays equal per chip, host and state; native rows listed as `SKIPPED` without their feature and `equal` with `--features nord-lle/sb-native,nord-lle/uop-native`; negative controls fail as they should (a different graph, a truncated message stream, a tier that never ran). The host side of the bridge allocates 0 times over 40 blocks of events (`forward_host_event`, `scan_params`, `end_block`, `drain_stamped`); live and offline host buffers are bit-identical and not silent.

**Real firmware, v1.66 images, `--ticks 400`, release build, run once by hand 2026-11-28:**

| Scenario | Chips loaded | ARM messages accepted | Tier rows run | Bus rows run | Result |
|---|---|---|---|---|---|
| `pno-key` | pno1, pno2, fx1, fx2 | pno1 6972, pno2 912, fx1 1844, fx2 1905 | `baseline/uop`, `sb/interp`, `sb/uop` | `AudioBus`, `ThreadedBus` 1 to 4 threads | all equal |
| `fx-chain` | pno1, pno2, org2, fx1, fx2 | (same ARM run) | same | same | all equal |
| `idle`, `org-key` | all / org2, fx1, fx2 | | pinned only | | `--write`, then `--check`: all four scenarios match their pin |

ARM-tier check: a one-line mutation of the superblock executor (`add_reg` plus 1, reverted) made `engine arm=sb sharc=interp` and `sharc=uop` report `DIFFERS` on `idle` at 100 ticks while the replays stayed `equal`; the committed synthetic tests do not catch it (the scripted ARM has no tiers).

Uop steps 98 % of the SHARC steps on the uop rows, 0 % on the interpreter rows; superblock entries 44,259 (`pno-key`) and 44,573 (`fx-chain`) on the `sb` rows. **Every chip stream and the host buffer are silent** (peak 0, non-finite 0) at 400 and at 4,000 ticks, the same finding as [lle-engine-run](lle-engine-run.md). So the pins fix the ARM and DSP state and the message stream, not audible output, and `idle` and `pno-key` differ in `state` only. Run time: a scenario's matrix about 2 minutes (400 ticks, release).

**Native features, same images, `--features nord-lle/sb-native,nord-lle/uop-native`, `pno-key` and `fx-chain` at 400 ticks:** all 8 non-reference tier rows ran and were equal. Two limits: on this host `native code active` is **no** (the ARM `sb-native` rows ran the superblock tier 2, `native::available()` is false), and the SHARC `uop-native` sources are stubs that degrade to tier 1 ([lle-engine spec](../specs/lle-engine.md) Tiers). So these rows show the feature builds and the request paths are exact, not that machine code ran. Without the features the same 5 rows are listed `SKIPPED (... needs a build with feature ...)`.

**Tests against the real pin:** with `NS4_LLE_DIR` set the pin test passed (4 scenarios, 16 s release); after changing one frame count in the pin file it failed naming `org2: pinned ... frames=723 / got ... frames=722`; with the variable unset the three firmware tests print `SKIPPED: NS4_LLE_DIR is not set ...` and pass.

## Implications

- A tier, bus or live change that moves one sample, one message or one core register shows up as a differing row, with the digest line of the chip that moved first.
- The exact reference itself is pinned only as far as the engine is driven: until a real chip produces sound, a pin proves determinism of state, not audio. The `silent` / `driven` label stops silence from reading as a pass.
- The replay equality covers the chips that are `Send` as built from `load.rs` slots (`CoreNode`, `SyNode`); the engine itself is single-thread, so the threaded bus is compared on the recorded stream, not run inside `LleEngine`.

## Follow-ups

- Turn on `sy-key` and `smp-key` when PR 728 drives SY and SMP; their images need a loader the current `ns4_dsp_ldr.py` lacks (or the layout of `load.rs` fixed for them).
- Rebase order: PR 721 (lockstep, golden and crossed tier tests) is in `main`; this change merged it (the conflicts were the `mod` block of `lib.rs` and one ROADMAP bullet; `tier_fixtures` is now a public module). PR 722 (threaded bus FIFO fix) is independent. The real-boot tier test of PR 721 (`tier_arm_tests`) and the engine rows here overlap on real firmware, so the firmware test runs the engine rows for `fx-chain` only. PR 731 (`audio_compare`) compares two renders by ear-level metrics (envelope, spectrum); this work compares bit digests. When 731 merges, `lle_golden` can write the WAVs of a failing row for it; nothing is duplicated.
- Longer runs (`--ticks`) until a chip speaks, then re-pin and read the `driven` labels.
- In-block sample offsets: when the engine applies `handle_event_at` offsets, extend the live test with offsets that cross a tick boundary.
- A threaded bus inside `LleEngine` would let the engine rows run on it directly.
- Replays with uop nodes on `ThreadedBus` 1..N (today the replays run interpreter nodes), and engine-side core writes (the SMP refill through `core_mut`), which `Replay` does not carry.
- A synthetic ARM with tiers (a tiny `Arm0` program) would let the committed tests exercise ARM tiers without firmware; today that evidence exists only with images and in `tier_arm_tests` / `tier_cross_tests`.
