# Golden audio: the fast and live paths equal the exact render

- **Checked:** 2026-11-28
- **Sources:** `crates/nord-lle/src/golden/` (harness), `crates/nord-lle/src/{engine,engine_tiers,tiers,tier_tests,tier_cross_tests,tier_lockstep_tests,tier_arm_tests}.rs` (engine, tiers, the synthetic tier tests, the real `Arm0` into tiered nodes, the lockstep state compare, and `tier_arm_tests::the_real_boot_is_identical_across_tiers_when_the_images_are_present`, the real-boot tier test of PR 721), `crates/nord-sharc/src/runner/{audio_bus,threaded_bus/}` (buses), `crates/nord-plugin/src/lle_bridge/`, `tests/lle_bridge.rs` (live bridge, the counting allocator around `process()`) and `tests/lle_offline_live.rs`, [lle-engine spec](../specs/lle-engine.md), [threaded-bus](threaded-bus.md), [lle-engine-run](lle-engine-run.md); local OS v1.66 update unpacked into git-ignored `.reference/` and `target/fw_unpacked/` (never committed, D20, D128).
- **Question:** how do we show, with a command that runs on every machine and one that runs where firmware exists, that no speed tier, bus or live path changes a sample of the exact render?

## 1. Method

The reference is the engine on the baseline tiers (interpreter on both sides, single-thread `AudioBus`). `Tap` wraps every chip as a `BusNode`, so the digest of each chip output, the host buffer and `LleEngine::digest()` (ARM state hash, routing counters, registers and data window of every core) come from one run. Digest = FNV-1a 64 over sample bits plus frames, non-finite count, peak, first non-zero frame.

| Check | How | Needs firmware |
|---|---|---|
| Pin | digests of each scenario equal the pin file | yes (pin made from the same images) |
| Tiers | engine rerun on every ARM tier x SHARC tier of `EngineTiers::all()` (rows the build lacks are listed `SKIPPED`), digests equal the baseline run of the same process. The SHARC side is exercised on the synthetic world; **the ARM side only on real firmware** (section 5) | no pin; firmware for the ARM tiers |
| Buses | the ARM messages each chip accepted are recorded (`Tap::post`), then replayed from inside each node's pass (`Replay`) on `AudioBus` and on `ThreadedBus` with 1..=N threads | same |
| Live | host MIDI through `LleBridge` (ring, offsets, drain) and the same events applied offline give identical host buffers, engine digests and, per chip (a `Tap` on each), identical accepted ARM message streams and output digests | no (synthetic engine, scripted ARM) |

Scenarios (`golden/scenario.rs`): `idle`, `pno-key`, `org-key`, `fx-chain`, `sy-key`, `smp-key` run (`sy-key` and `smp-key` since PR 728 and the boot stream below; a scenario that cannot run prints `PENDING`). A scenario fixes the loaded chips, the notes and, for `sy-key` and `smp-key`, the program (`DIR/arm/eeprom-sample.bin`, made by `tools/make_program_eeprom.py` from a SAMPLE program such as "Acoustic Guitar"; without the file the directory's `arm/eeprom.bin` is used and the `images` fingerprint says so); which chip sounds is the firmware's decision, so each stream is labelled `silent` or `driven` next to its digest.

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
# host buffer of each scenario run as a 32-bit float stereo WAV (with --check or --write); see core-vs-lle-audio.md
cargo run --release -p nord-tools --bin lle_golden -- --dir $NS4_LLE_DIR --scenario pno-key --ticks 12000 --check --wav C:/tmp/core_vs_lle
# ARM posts of every chip (silent ones too) go to DIR/<scenario>_<ticks>_<chip>_posts.txt with --wav
# another note script (more keys per run; the pins differ, so write to a scratch --dir): add --notes 36,48,60,72,84
# a new golden directory needs boot_log.jsonl next to arm/ (copy it): without it the B3 programs run silent on every chip, no error
# sustain pedal (CC 64 = 127 before the notes, 0 after them; opt-in, the default pins have none): add --sustain with --matrix or a scratch --pins file ([pedals-firmware](pedals-firmware.md) s8)
cargo test --release -p nord-lle golden::fw_tests -- --nocapture       # same checks as tests
# native tiers: add --features nord-lle/sb-native,nord-lle/uop-native to the cargo run / test
```

**Boot stream (`DIR/boot_log.jsonl`, optional).** The Rust `Arm0` installs its fake DSP ports after the boot, so the real boot's DSP messages (80,815, of them 290 for SY) reach no chip ([lle4-live-audio](lle4-live-audio.md), D265). When `DIR/boot_log.jsonl` exists (`tools/arm_bulk_tables.py capture --out DIR`, the file `lle_engine_run --boot-log` reads) the firmware world wraps the booted ARM in `BootLogArm`, which hands those messages to the engine on the first tick; the wrapper forwards the ARM tier calls, so the superblock rows still run. The file's bytes enter the `images` fingerprint, so a pin made without the stream says it was made on other images. Measured (2026-11-30, local v1.66 images, PNO core 1 and 2, SY and SMP, factory EEPROM, 400 ticks): without the file `idle` routes 0 messages to SY, with it 290 (`sy=290`, `smp=1528`, `pno1=29437`, `pno2=19419`); the `images` and `state` pins of `idle` and `pno-key` change, every audio digest stays `0e03b6b7aadd6665` (all streams silent); `--matrix` on both scenarios: `arm=sb` rows equal with 43,867 and 44,427 superblock entries, `sharc=uop` 91 % uop steps, every bus replay equal (EMPIRICAL, one run, no ORG and FX images). Unit tests: `golden::fw::tests::a_boot_log_in_the_directory_is_read_and_changes_the_fingerprint`, `load::boot_log::tests::the_wrapper_passes_the_tier_through_to_the_inner_host`.

**SY and SMP scenarios.** `sy-key` and `smp-key` load their chip with FX 1 and 2 and boot with `DIR/arm/eeprom-sample.bin` when the directory has it. `SyNode` runs `SyModel::pass` and has no uop path, so when every loaded chip is SY or SMP the `sharc=uop` rows are `SKIPPED` with that reason instead of `FAILED ... vacuous` (a run that also loads FX or a tone chip keeps them). Measured 2026-11-30 (local v1.66 images, PNO 1 and 2, SY, SMP, boot log, sample EEPROM made from \"Acoustic Guitar\", 2,500 ticks, one run, no ORG and FX images): `sy-key` `sy=290`, `smp-key` `smp=1540` (1,528 with the factory EEPROM); both scenarios: `arm=sb sharc=interp` equal (65,451 superblock entries), `sharc=uop` rows `SKIPPED`, bus replays equal; `--write` then `--check` at 400 ticks match; removing the sample file changes the `images` fingerprint (\"another firmware, regenerate the pins\") and the `state` digest. Audio: both streams silent. Unit tests: `matrix::tests::a_run_of_only_sy_and_smp_has_no_uop_rows_to_fail`, `fw::tests::a_scenario_eeprom_replaces_the_default_for_that_scenario_only`, `cli::tests::a_pending_scenario_is_listed_and_not_run`, `tools/tests/test_make_program_eeprom.py`.

Pin file: `.reference/golden/lle-golden.txt` (git-ignored; `NS4_LLE_GOLDEN` overrides). Test knobs: `NS4_LLE_TICKS` (default 400), `NS4_LLE_THREADS` (default 4), `NS4_LLE_GOLDEN_REQUIRE=1` (every skip fails: no `NS4_LLE_DIR`, no pin file, no pin for a scenario). Without `NS4_LLE_DIR` the firmware tests print `SKIPPED: NS4_LLE_DIR is not set (no firmware images), golden digests not checked` straight to stderr, so the line shows without `--nocapture`. `NS4_LLE_DIR` set but unusable (missing files, no DSP image) fails. `lle_golden --synthetic --write` needs `--pins FILE` and refuses the default pin file: the synthetic digests use the same `name@ticks` keys as the real ones.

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

**Synthetic world** (committed tests, any machine): all four runnable scenarios, 160 ticks: every tier row and the `AudioBus` and 1, 2, 3 and 4 thread `ThreadedBus` replays equal per chip, host and state; native rows listed as `SKIPPED` without their feature and `equal` with `--features nord-lle/sb-native,nord-lle/uop-native`; negative controls fail as they should (a different graph, a truncated message stream, a SHARC tier that ran no uop step, an ARM tier whose host reports 0 superblock entries). Live and offline host buffers, engine digests and per-chip ARM post streams and output digests are bit-identical and not silent; without the forwarded events all three differ. The ARM there is the scripted `EchoArm`, so the post streams show the bridge delivered the same events at the same ticks, not what the firmware ARM does with them. Allocation: `forward_host_event` and `drain_stamped` into a preallocated sink make 0 allocator calls over 40 blocks (a positive control shows the counter counts); `scan_params` and `end_block` are not exercised there, the real `process()` with bound parameters and an attached backend is counted in `nord-plugin/tests/lle_bridge.rs`.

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

## 5. What the ARM tiers do and do not show (mutation check, 2026-11-28)

The synthetic world drives the chips with `EchoArm`, a scripted ARM with no tiers: `set_tier` does nothing and the matrix prints `sb entries n/a` (row note: "host ARM has no tiers"). `unexercised` therefore fails an ARM tier row only when the host reports tier statistics and `sb_enters == Some(0)`; with `None` it cannot tell, and the note says so. A test world with a real `Arm0` (`golden/arm_world_tests.rs`, the timer-handler program of `tier_cross_tests`) enters superblocks (the guard sees `Some(n > 0)`) but does not exercise ARM arithmetic: the handler is taken by the interpreter.

Mutation, `.wrapping_add(1)` in `add_reg` of `nord-arm/src/machine/sb/exec_alu/special.rs` (and `add_imm`, same file), `cargo test -p nord-lle --all-features`: **all tests pass, golden and `tier_cross_tests` included**. So on a machine without firmware nothing in `nord-lle` shows that an ARM tier is exact; `nord-arm`'s own suites do (`exec_alu`). ARM-tier equality in the golden harness is evidence only with `NS4_LLE_DIR` (the matrix on real v1.66 images, 44,259 superblock entries on `pno-key`) and in `tier_arm_tests`' real-boot test. The SHARC tiers and the buses are different: mutating the uop store fails six golden tests, mutating `Replay::run_pass` fails five (reviewer's runs). The threaded replays use interpreter nodes only (uop with threads 1..N is not run).

`tier_arm_tests::the_real_boot_is_identical_across_tiers_when_the_images_are_present` and `golden::fw_tests::every_tier_and_bus_equals_the_baseline_when_the_images_are_present` both run every tier combination on the real boot, so with images they overlap on the real boot. The golden test therefore runs the engine tier rows for `fx-chain` only (`run_matrix_rows`) and the bus replays for every scenario; the first test keeps its `drive` traces at four points of the run and the tier report.

## 6. Why every stream was silent, and what changed (2026-12-04)

- **Checked:** 2026-12-04. **Sources:** `crates/nord-lle/src/golden/{fw,scenario}.rs`, [lle4-live-audio](lle4-live-audio.md), local v1.66 images (`C:/tmp/lledir3` plus FX and ORG from `ns4_dsp_ldr.py`), "B3 Old Forest" stored with `tools/make_program_eeprom.py`.
- **Question:** the key reaches the ARM and the chips run; where does the golden's signal go to zero?

Two inputs of the working path (`tests/live_audio.rs`) were missing from the golden world, each enough for silence alone:

| Missing input | Effect | Evidence (6,000 ticks, `pno-key`, v1.66, one run) |
|---|---|---|
| **Volume event.** `Arm0` models no panel, so FX Core1's master word `DM(0xB6518)` stays 0 and FX outputs exact zero for any input | FX1 and host zero even when PNO core 1 sounds | organ program, no event: `pno1` driven (peak `3dcae3d5` = 0.1, first tick 1,360), `fx1` and `host` peak 0. With the event: `fx1` = `host` peak `3c75490c` = 0.0150 (first tick 1,364), the value of [lle4-live-audio](lle4-live-audio.md) s3 |
| **A program that sounds.** The directory's `arm/eeprom.bin` recalls a piano; a piano needs the SMP chip and the piano library the ARM cannot read (no FAT/NAND model) | every tone chip zero | factory EEPROM, event sent: all streams peak 0 |

So the chain "MIDI note, ARM layer, DSP messages, PNO core 1, FX1, host" is alive. The note reaches the ARM (the PNO core 1 stream changes at tick 1,360 only with an organ program), and `fx2` stays silent as before (open, [lle4-live-audio](lle4-live-audio.md)). Silence of the golden was a harness input gap, not a model gap, for `pno-key` and `fx-chain`.

Change: `FirmwareWorld::arm_messages` appends `master_volume_message(127)` to the boot stream (level ASSUMED, the real one is a panel setting; the `images` fingerprint carries `volume127`, so old pins say "another firmware, regenerate"). `pno-key` and `fx-chain` boot with `DIR/arm/eeprom-organ.bin` when present (B3 Old Forest; without it they fall back to `arm/eeprom.bin` and stay silent, as before).

Result (6,000 ticks, `lle_golden`, local images with FX): `pno-key` `pno1` driven 0.1, `fx1` and `host` driven 0.0150, `fx2` and `pno2` silent; `fx-chain` `pno1` driven (peak `3e3d0009`), `fx1` and `host` driven (`3ce22c83`). `org-key` stays silent: B3 Old Forest sounds on PNO core 1, which that scenario does not load, and ORG core 2 is not driven by it. `sy-key` and `smp-key` stay silent with the sample EEPROM: [lle4-live-audio](lle4-live-audio.md) s1 says the ARM starts no SY or SMP voice because the sample library is read through FAT/NAND, which `Arm0` does not model; the paced `arm_dsp_route.py` run (lane peak 0.054) uses the Python harness's own storage. Next smallest step for SY and SMP: trace what the ARM's sample-voice start waits on (the library scan) in the golden world; not done here.

`--matrix` at 2,500 ticks on `pno-key` and `fx-chain` (organ EEPROM, volume event): every `arm=sb` and `sharc=uop` row and the `AudioBus` and 1 to 4 thread replays equal, no `DIFFERS` (one run each; native rows `SKIPPED`).

The first non-zero frame is at tick 1,360, so pins shorter than about 1,400 ticks (the default 400) still read `silent`: use `--ticks 2500` or more to hear it.

## 7. Why `sy-key` and `smp-key` stay silent (2026-12-04)

- **Checked:** 2026-12-04, local v1.66 images (`C:/tmp/lledir3`), `eeprom-sample.bin` ("Acoustic Guitar"), base PR 797 plus `main` of the same day. **Sources:** `tools/arm_dsp_capture.py` `bind_samples`, `tools/arm_sample_probe.py`, [sy-fifo-pace-census](sy-fifo-pace-census.md) s5, `crates/nord-lle/tests/sample_layer_gate.rs`, `lle_golden` (new `posts=` line per chip).
- **Question:** following one note from the ARM to the SY and SMP output, where does the golden signal stop?

Trace (2,500 ticks, note on at tick 312, off at 1,562; one run, EMPIRICAL):

| Step | `sy-key` result |
|---|---|
| Messages the SY accepts | `sy posts=290 after-pass-2=0 last-pass=0`: only the boot log. The ARM sends comm 3 nothing before or after the note, with the factory or the sample EEPROM |
| ARM synth layer 0 (`[0xC05B028C]`) | flag byte `[obj+0x4BC]` = 1 (SAMPLE, set by the recall) from the boot to tick 2,000, enable word 0, sample slot list present, **`[slot list]` = 0 at every sampled tick (boot, 100, 311, 400, 2,000)**; layers 1 to 4 unflagged |
| Everything downstream | SY lane, FX input and host peak 0 (`7d2d3c8684678c25`): nothing was posted, so nothing can sound |

The first missing step is therefore on the ARM side, before the FIFO: the recall sets the sample flag and the sample id but never loads a sample (no storage model in `Arm0`), so the synth voice event `0xC01EC690 -> 0xC01E72C4` ends before any SY message. The Python path audible at lane peak about 0.054 runs `bind_samples` first (the real loader `0xC01D710C` on a served `.nsmp4`, then `0xC01E5978` per flagged layer, ASSUMED sample id 1); the golden never does. This is the finding of `arm_sample_probe.py` reproduced on the Rust boot. It also explains why D275 (pace 1) and the SY model could not move the golden: the SY model never gets a voice to pace. The group-aware pace stays a separate question; it can matter only after a sample is bound, and is not needed to explain the silence.

`smp-key`: `smp posts=1540 after-pass-2=1516 last-pass=399`, all the program-load tables, nothing the sample layer needs. A SAMPLE program is voiced by the SY, not the SMP (the SMP is the piano chip), so `smp-key` loads the wrong program as well as no library. Inferred, not run here: it needs a piano program and a bound `.npno` (`ArmHost::bind_piano`, [piano-sound-load](piano-sound-load.md), OQ49), which the golden world never calls.

Not changed: no harness fix is made. Binding a sample is a model addition (ARM storage), not a wiring gap, and needs a local `.nsmp4` from the factory backup at run time (D20). Smallest next step, in order: (1) a Rust `bind_samples` beside `sound_bind.rs` reading `DIR/arm/sample.nsmp4`, run after the recall and before the note; (2) re-run `sy-key` and read the `posts=` line: if the SY now gets about 306 messages the voice start is alive and the remaining question is OQ22 (`e`) and the pace, tested then; (3) for `smp-key` a piano program plus `bind_piano`. The new `posts=` line in `lle_golden` and `sample_layer_gate` give the before and after numbers.

## 8. A bound sample starts the SY voice, but the SY stays silent (2026-12-04)

- **Checked:** 2026-12-04, local v1.66 images (`C:/tmp/lledir3`), `arm/eeprom-sample.bin` ("Acoustic Guitar"), `arm/sample.nsmp4` = member `Samp Lib/Accordion_Harm/Carina Accordion 1_PS 4.1.nsmp4` of the factory backup (1,098,416 bytes, extracted by hand, never committed). **Sources:** `crates/nord-lle/src/sample_bind.rs`, `golden/fw.rs`, `tests/sample_layer_gate.rs`, `tools/arm_sample_probe.py`.
- **Question:** does binding one sample, as the Python harness does, make the golden `sy-key` sound (the next step of s7)?

Change: `sample_bind::bind_samples` serves the `.nsmp4` as library entry 1 (`Library::sample_descriptor`: the lookup repeats the file length at `out + 4`), writes the one directory entry, runs the firmware's sample loader `0xC01D710C` (returns 0, "Sample is ok") and the slot binder `0xC01E5978` for each SAMPLE-flagged layer. The golden world runs it after the boot and before any note for `sy-key` when `DIR/arm/sample.nsmp4` exists (`Scenario::sample`); the `images` fingerprint carries the sample bytes (a directory without the file runs unbound as before).

Result (2,500 ticks, one run, EMPIRICAL):

| Step | Before (s7) | With the bind |
|---|---|---|
| Layer 0 `[[obj+0x4C0]]` | 0 | `1` (pool object), loader status 0 |
| `sy posts=` | 290, after pass 2: 0 | **307**, after pass 2: **17**, all at pass 283 (the note on is at tick 312) |
| SY voice 0 state `DM(0x92414)` | `0x1C07B0` (idle) for the whole run | `0x1C07B0` to `0x1C083C` at the note on, then unchanged to tick 2,400 (the note off at 1,562 sends nothing) |
| pitch entries `DM(0x9354A..)`, step word `DM(0x9242D)` | 0 | 0 |
| SY lane, host peak | 0, `silent` `7d2d3c8684678c25` | 0, `silent` `7d2d3c8684678c25` |

The 17 messages are the voice setup: state `RESET 0x1C0794` twice, voice parameters `DM(0x92416, 0x92420, 0x92421, 0x9240A..0x9240F, 0x92413)`, state `PREPARE 0x1C07CD`, then `0x92433`, `0x9243B`, `0x921A6`, `0x92432`. The step 1 finding of s7 is therefore fixed (the ARM now starts a SAMPLE voice, 306 to 307 SY messages as in the paced census), and the next missing step is after the PREPARE state: the ARM sends no `GO 0x1C084C` and nothing else for the SY, so the voice never plays and `e` (OQ22) is still never written.

Checked and ruled out in the same run (local probes, not committed):

- **Pace and groups:** all 17 messages arrive in one bus pass and the unpaced SY takes them in one interrupt; the state moves `0x1C07B0` to `0x1C083C`, so the SY processed the PREPARE group. A group-aware pace is not the cause.
- **Return path:** the ARM's SPI reads of the SY (`DspReturn`, shadow plus idle mask only; the live layer of `arm_dsp_return.py` is not ported) stop at tick 330 (42,418 reads, constant to tick 2,000). Copying the SY's voice records `DM(0x92400..)` and `DM(0x92180..0x921BF)` into the return shadow every tick changed nothing (same message counts, same state): so the missing live layer is not what holds the ARM.
- **Candidates left** (from [sy-fifo-pace-census](sy-fifo-pace-census.md) s5, none tried): the SPI1 poll feed of `arm_dsp_live --poll-advance 64` (D143: lets the ARM's voice gate run; the Python bind happens after the load and idle phases, 400 ticks later in a settled state), the stand-in sample in the SY flash (`--ns4b`, `epchain`), and the bind time (here at the end of the boot, there after the idle phase).

`--matrix` (`sy-key`, 2,500 ticks, one run): `arm=sb sharc=interp` equal (65,054 superblock entries), the `AudioBus` and `ThreadedBus` (1 thread, the only threaded row this run printed) replays equal, `uop` rows `SKIPPED` (SY has no uop path); the bound sample does not touch tier or bus determinism. `smp-key` is unchanged (needs a piano program and `bind_piano`).

Next smallest step: bind the sample after the idle phase (tick about 400, as the Python harness) instead of at the end of the boot, then add the SPI1 poll advance; read `sy posts=` and the voice state after each.

## 9. Bind time, release poll and flash: the ARM still sends no GO (2026-12-04)

- **Checked:** 2026-12-04, same images and sample as s8. **Sources:** `sample_bind_at.rs` (`BindAtArm`), `crates/nord-arm/src/machine/dsp_return.rs`, [sy-live-chip](sy-live-chip.md) s1 and s2, listing of `0xC01E2690..0xC01E3200` (capstone, local `bank0_CODE.bin`).
- **Question:** which of bind time, SPI1 poll advance (D143) and the flash stand-in gets `GO 0x1C084C`, `DM(0x9354A..)` or a non-zero SY lane?

| Step | Change | `sy posts=` | GO / pitch / lane |
|---|---|---|---|
| 1. Bind time | `BindAtArm` binds at tick 0, 100, 200, 300 (before the note at 312) or 400 (after it) | 307 / 17 for 0 to 300; 290 / 0 for 400 (no voice, the layer was empty at the note) | none |
| 2. Poll advance | see below | 307 / 17, same 17 messages | none |
| 3. Flash stand-in | not run: it feeds the SY, and the ARM never reaches its GO store | | |

**Step 2 finding.** After the PREPARE state (`0x1C07CD`) the ARM polls SY `DM(0x9219A)` (the release mask) inside tick 313, the tick that sends it: 42,418 reads of `0x9219A` before it gives up (`pc 0xC01E26FC`: `tst cache, mask; beq` keeps polling while the bit is clear). `DspReturn` answered that word with a constant 0. The real SY sets bit `k` when voice `k` reaches the release state `0x1C083C`, which it does in the same pass (s8: `0x1C07B0` to `0x1C083C`), but the ARM polls before the engine delivers the tick's messages, so a live read cannot see it (the same ordering problem as [sy-live-chip](sy-live-chip.md) s1, `--poll-advance 64` there). The Rust return source has no live layer, so `DspReturn` now models the bit: PREPARE sets it, GO, reset or idle clear it (`sy_release`, ASSUMED, test `a_prepared_voice_raises_its_release_bit_until_go_reset_or_idle`). Effect: the wait passes at the first read (5 reads in tick 313 instead of 42,418), `0xC01E270C` and `0xC01E28E0` are hit once.

**Where the ARM stops.** With the wait passing, hit counters (probe, not committed) show the ARM continues through `0xC01E28E0`, `0xC01E2A84`, `0xC01E28FC` and `0xC01E29A4` (the per-voice table call at `[voice + 0x30]`), then leaves the function. The two stores of `0x1C084C` (literal `0xC01E31C4`, loaded at `0xC01E2C2C` and `0xC01E2F54`, inside the dispatch on `[voice + 0x30]` at `0xC01E2AE8`) are never executed, and the dispatch entry `0xC01E2AD4` is never hit. No SY message follows the 17 and the note off sends none. Result at 2,500 and 6,000 ticks: `sy` and host `silent` (`7d2d3c8684678c25`, `355633b0983d6065`), pitch entries and `DM(0x9242D)` 0.

So the blocker is ARM side and later than the release wait: the voice object state `[voice + 0x30]` that the dispatch needs is not reached. What sets it is not known here (the Python runs reached GO with the same ARM code and a live chip, so something the chip, or the harness around it, provides after PREPARE differs: candidates are an SY reply read other than `0x9219A` and `0x92196`, a timer or interrupt event the Python harness injects, or the SPI1 stand-in RAM of D143). Next smallest step: in the Python run that reaches GO (`arm_dsp_live.py --poll-advance 64 --return-path`, Acoustic Guitar, `--ns4b`), log `[voice + 0x30]` and every `0xC0066E64` / `0xC00119A4` read and interrupt injection between PREPARE and GO, and compare with the Rust run; add the first difference.

## 10. Python against Rust: a clock inside the interrupt and a PREPARE gap get the ARM to GO and `sy-key` is `driven` (DC only, see s11) (2026-12-04)

- **Checked:** 2026-12-04, same images and sample as s8. **Sources:** `tools/arm_dsp_live.py --poll-advance 64 --return-path` (Acoustic Guitar, `--ns4b`) traced with a wrapper outside the repo, Rust probes with `Hook::Count` (not committed), listings of `0xC01E2690..0xC01E3200`, `0xC0011B60..0xC0011D0C`, [sample-voice-gate](sample-voice-gate.md).
- **Question:** why does the ARM never reach `GO 0x1C084C` in Rust, and what does the SY do once it does?

**Finding 1: the voice update runs inside the timer interrupt, where time stands still.** After the note (tick 312) tick 313 retires 2,200,000 instructions instead of about 200,000: the extra 2,000,000 are the cap of `call_preserving` for the injected timer interrupt (`Machine::inject_irq`), which runs `0xC01E24F0` (hit count 1, entered from the interrupt, not from the main loop that sits in the idle loop `0xC00A03D8..0xC00A0484`). Inside it the wait loops read the tick word `0x80001DC0`, which is frozen while the real timer is on (`tick_step` 0: only the interrupt counts), so a deadline never passes. The only exits left are the SPI words: the first loop (`0xC01E29A4`, threshold `status * 15 * 16`) and the second (`0xC01E3114`, exit when `[sp + 0x108] >= 4 or 6`) both read `0xC0011B60`, the SPI word read `(ctx, chan, cmd, out)` (two 16 bit RX reads composed into `*out`). In Rust the SPI window returns 0, so the second loop spins 1,948 to 6,472 times until the cap discards all of it (`call_preserving` restores the registers): no GO store, no message. In Python the SPI registers are plain RAM, so the loops see the test pattern cycle `0, 3, 1, 0x3F, 0x10001, 0x80000000, 0x0F0F0F0F, 0xFFFFFFFF` (D143) and exit.

**Fix 1 (ASSUMED step): the tick word counts inside an interrupt.** `Machine::irq_tick_step` (default 0, frozen as before) makes `inject_irq` run the handler with the tick word advancing that many counts per read, continuing from the value the firmware holds, then freezes it again. `BindAtArm` sets it to `IRQ_TICK_STEP = 1` at the bind. The deadlines now pass, the loops leave by their timeout path and the ARM sends the same 23 SY messages as Python, ending in GO `0x1C084C`: identical run (hash `558156a76494eca1`) for steps 1, 4, 64 and 1000, and identical to the first version of this section, which stood in the SPI word read `0xC0011B60` with Python's RAM cycle instead (that hook, `Hook::SpiWordRead`, is removed). Tests: `the_tick_word_counts_inside_an_interrupt_only_when_asked`, `the_voice_update_reaches_go_once_time_runs_inside_the_interrupt`.

**Finding 2: PREPARE and GO reach the SY in one pass.** Python spaces them 10 SY passes apart (pass 814 to 824) while the ARM waits `0x3C0 + 0x78` timer counts; the Rust ARM now waits them out, but inside one interrupt where no DSP runs, so the engine delivers PREPARE, the six words and GO before the same SY pass. With GO in the same pass the voice stays `silent` (`7d2d3c8684678c25`, `posts=313 after-pass-2=23 last-pass=283`).

**Stand-in (ASSUMED): `BindAtArm::with_prepare_hold(12)`.** Still needed with the clock (hold 0 stays `silent`, `7d2d3c8684678c25`). The messages sent after a voice PREPARE (`word2 == 0x1C07CD`, comm 3) wait 12 ticks before the SY sees them (`PREPARE_HOLD_TICKS`, in the fingerprint with the bind tick). Test: `messages_after_a_prepare_wait_for_the_hold`, and `sy_key_sounds_once_the_sample_is_bound_and_the_stand_ins_run` (needs `NS4_LLE_DIR`).

| Hold (ticks) | `sy` lane at 2,500 ticks | peak | first non-zero frame | last SY pass |
|---|---|---|---|---|
| 1 | `silent` `7d2d3c8684678c25` | 0 | none | 283 |
| 3 | `driven` `b135c09711ced221` | `3d5cf1fe` | 570 | 285 |
| 6 | `driven` `111f02b5401beeb1` | `3d5cf1fe` | 576 | 288 |
| 12 (used) | `driven` `558156a76494eca1` | `3d5cf1fe` | 586 | 293 |
| 30 | `driven` `1525ea08d8700091` | `3d5cf1fe` | 620 | 310 |

The peak is the same for every hold of 3 or more, the onset moves with the hold. **`--matrix`, `sy-key`, 2,500 ticks:** host and `sy` `driven` `558156a76494eca1`, `arm=sb sharc=interp` equal (65,566 superblock entries), `AudioBus` and 1-thread `ThreadedBus` replays equal; the `uop` rows are skipped (the SY and SMP run `SyModel::pass`, no uop path). Digests are local pins only.

**Still open.** The hold stands in for the DSPs running during the ARM's wait: the principled fix lets the engine run SY passes while the interrupt waits (the interrupt would have to yield to the bus, not only count time). Nothing here proves the 12 tick hold or the counts per read against the hardware; what runs is the SY voice state machine on the Python message log; its output is a DC level (s11). The peak `3d5cf1fe` (0.054) is a DC level, see s11. `smp-key` still needs a piano program and `bind_piano`.

## 11. What `driven` means here: a DC level, and the pitch entry `e` is never written (2026-12-04)

- **Checked:** 2026-12-04, `sy-key` at 2,500 ticks, bind at 200, note 60 at tick 312, clock and hold of s10. **Sources:** a probe test (not committed) that stepped the engine and read the SY core (`Core::dm_read`, `Core::watch` on `DM(0x93500..0x935A0)`), the host stereo buffer. **Question (peer, PR 804):** after GO, is `DM(0x9354A + index)` written, by whom, and does the rendered note have the pitch of key 60?

| Tick | `DM(0x92414)` voice 0 | `DM(0x9242D)` | `DM(0x9354A..0x9357F)` | Window words that are non-zero |
|---|---|---|---|---|
| 305, 311 (before the note) | `0x1C07B0` idle | 0 | all 0 | `0x93580`, `0x9358E..0x9359F`: list links and `0x28`, `1` constants |
| 313 (PREPARE sent, held) | `0x1C07B0` | 0 | all 0 | same 17 words |
| 316, 320 (PREPARE seen) | `0x1C083C` release | 0 | all 0 | same |
| 325 to 2,499 (GO seen) | `0x1C0851` playing | 0 | all 0 | same |

- **(1, 2) VERIFIED by the probe above:** the pitch entries stay 0 for the whole run, the step word `DM(0x9242D)` stays 0, and the data watch on `DM(0x93500..0x935A0)` logged 0 writes. The 17 non-zero words are the same before the note, so they are the SY image defaults, not stores of this run. Nothing, neither the SY code, the ARM messages, a hook nor a DMA, writes `e`. The stand-ins (`irq_tick_step`, `with_prepare_hold`) only move time and message delivery; none injects a value into the SY.
- **(3) What `driven` is:** the host and `sy` buffers hold a constant `-0.0539417` from frame about 836 to the end (min `-0.05394172`, max 0, 4,520 frames, first non-zero frame 586, ramping from `-2.5e-4`); zero rising zero crossings. It is the voice's DC level with no oscillation, which fits `e` = 0: the step is `ratio(e) * 0.05 / word` ([sy-pitch-entry-writer](sy-pitch-entry-writer.md)), so a zero entry gives a stopped oscillator. The earlier label "sounds" in s10 and the PR text was wrong: `driven` only says the peak is above 0 and the first non-zero frame exists.
- **(4) Pitch of note 60:** not measurable: there is no fundamental (DC). The note-60 comparison has to wait for `e`.

**OQ22 (the writer of `e`) is narrowed, not answered.** New in this PR: the ARM now takes a sample voice from PREPARE to GO and the SY reaches the playing state `0x1C0851` with the same 23 messages as Python, so the missing pitch entry is not an ARM message gap before GO (EMPIRICAL, run above). The writer is still one of the paths listed in OQ22: a DSP-side transfer (SPI flash or external-port DMA, the AMI banks) the engine does not run, or a later ARM message the Python run also lacks. The Python run itself has the same open question ([sy-pitch-entry-writer](sy-pitch-entry-writer.md)), so the next step is not a Rust fix but the flash directory model of D176/D196. `peak 3d5cf1fe` is the DC level, not a level to compare with the Python render.

## 12. A modelled pitch entry makes the voice oscillate at the right rate, the sample data is still missing (2026-12-04)

- **Checked:** 2026-12-04, `sy-key`, 2,500 to 6,000 ticks, bind at 200, note 60 at tick 312. **Sources:** probe tests (not committed), `nord_core::sinc::step_join` (`table_entry_for_key`, `unpack_ratio`), [sy-pitch-entry-writer](sy-pitch-entry-writer.md) s2.
- **Question:** if `e` is supplied, does the SY voice play at the pitch of note 60, and is the writer then still the open gap?

**Stand-in (ASSUMED): `BindAtArm::with_pitch_entry`.** Just before the GO state message of voice 0 it sends the SY a path 1 write `DM(0x9354A) = table_entry_for_key(key)` (slot 0, lane x low half, the slot the ARM's own pair block word selects, s11 and the pitch note s2), with `key` from the last note on. For key 60 that is `0x316` (ratio 0.2411). It is the entry the D65 model needs, not a value read from firmware: **the writer of `e` is still not found.** Tests: `the_pitch_entry_is_written_just_before_the_go_of_voice_zero`, `sy_key_oscillates_once_the_pitch_entry_is_written`.

**Results (`sy-key` 2,500 ticks):** `sy posts=314 after-pass-2=24`, host and `sy` `driven` `02a3810ffbe602fd`, peak `3fadf27f` (1.357), first frame 586; `--matrix` equal (`arm=sb sharc=interp` 67,585 entries, `AudioBus` and 1-thread `ThreadedBus` replays). The output now oscillates (min -1.36, max 0.57) instead of holding -0.0539.

**Pitch (EMPIRICAL, DFT of 4,000 frames at 43,402.34 Hz):** the strongest component is 2,192 Hz at key 60, 1,096 Hz when the entry is made for key 48 and 4,384 Hz for key 72 (checked with a temporary key offset, removed): the voice rate follows `e` exactly one octave per 12 semitones. The step is native: the ARM zone word `0x921A6 = 0x3c748500` equals `zone_word(60, 35054)`, `ratio(0x316) * 0.05 / word = 0.8077 = 35054 / 43402`, so the sample is read at its own rate. 2,192 Hz = 35054 / 16.0: **the voice plays a loop of 16 source samples**, not the accordion note. The fundamental of note 60 (261.6 Hz) is therefore not reached, and not because of the pitch: the sample data the SY reads is not the stream of the program (the ring refill from real sample data, D153, and the AMI banks are not modelled; the ring holds whatever the image default and the refill stand-in give).

**OQ22 now:** the entry (writer) is a modelled stand-in and the rate is right; what is missing for a real tone at note 60 is the sample stream the voice reads (`sample-stream-audio.md`, `dsp-flash-dma-model.md`). The writer of `e` stays open on the hardware side.

## 13. Decoded sample PCM fed into the voice ring: `sy-key` plays note 60 plus a strong 1.3 kHz is the sample's 5th harmonic (2026-12-04)

- **Checked:** 2026-12-04, `sy-key`, 2,500 ticks (golden) and 9,000 ticks (gate test). **Sources:** `crates/nord-sharc/src/runner/pcm_feed.rs`, `crates/nord-lle/src/sample_pcm.rs`, [sample-stream-audio](sample-stream-audio.md) (D150, D154), `tests/sample_layer_gate.rs`.
- **Question:** with the pitch entry modelled (s12), does a real sample stream turn the 16 sample loop into the note?

**Stand-in (ASSUMED, as D150): the PCM feed.** The synthetic staging header (D111) makes the unpacker produce a 16 sample junk loop. The feed bypasses the unpacker: each refill writes the decoded PCM of the bound sample (`arm/sample.nsmp4`, root key 60 zone) into the 128 frame ring ahead of the read position (`DM(rec+0x2B) >> 25`), scaled 2^-6, through the 1 pole tail (`y = -c1 x + c0 y`, `c0`/`c1` = `rec+0x20/0x21`), and adds the unpacker credit (`rec+0x10`). `SyNode`, `TierNode` and `BusNode::set_pcm_feeds` carry it so the engine and the replays run the same feed (an earlier wiring in `send_nodes` alone had no effect on `LleEngine`).

**Results (`sy-key` 2,500 ticks):** `sy posts=314`, host and `sy` `driven` `5e3317cbcd5a9fc1`, peak `3f124f9d`, first frame 586; `--matrix` equal (`arm=sb sharc=interp` 67,585 entries, `AudioBus` and 1-thread `ThreadedBus` replays).

**Spectrum (EMPIRICAL, DFT, 4,096 frames at 43,402.34 Hz):** the output now has a component at 258 to 262 Hz (note 60 is 261.6 Hz) and its octave near 524 Hz; the 16 sample 2,192 Hz tone is gone. A second, equally strong component sits near 1,300 Hz. **Cause (EMPIRICAL, temporary probe on `ring_pcm` with no tail, 4,096 frames at 35,054 Hz from frames 2,000 and 8,000):** the decoded Carina Accordion 1 stroke itself peaks at 1,306 to 1,308 Hz, the 5th harmonic of 261.6 Hz (5 x 261.6 = 1,308); the voice plays the zone at its native rate, so it is the sample's content, not the feed or the tail. Gate test `sy_key_plays_note_60_once_the_sample_stream_is_fed` asserts only that 258 to 265 Hz carries more than half of the strongest bin from 80 Hz to 3 kHz.

**PREPARE hold sweep (EMPIRICAL, `sy-key` 2,500 ticks, `PREPARE_HOLD_TICKS` temporarily 3 / 6 / 12 / 30):** first frame 570 / 576 / 586 / 620, peak `3f124f9d` at 3, 6 and 12 (`3f0fa2ea` at 30), hashes differ. The hold moves the onset and the exact digest, not the pitch or the level, so it is a timing stand-in; the pin must be written with the committed 12.

**OQ22 now:** with the entry (s12) and the sample stream (this section) modelled the golden sounds like a note 60 sample voice. Still modelled, not real: the entry `e` (hardware writer open), the PCM feed instead of the unpacker, the 12 tick PREPARE hold. Open: the level against the oracle (the Python runs in `C:/tmp/pyrun` carry no sample PCM and report no lane peak, so there is no level to compare; it needs a `sharc-ref` run of this program through `tools/sample_stream_audio.py`, which needs the factory backup and `unicorn`), `smp-key`.

## 14. The PREPARE hold is replaced by message ages: the SY runs while the ARM waits inside the interrupt (2026-12-04)

- **Checked:** 2026-12-04, `sy-key`, 2,500 ticks, bind at 200, note 60 at tick 312. **Sources:** `crates/nord-arm/src/machine/{grouper,sysbus,boot}.rs` (`Message::age`, `SysBus::irq_t0`), `crates/nord-lle/src/irq_delay.rs`, `crates/nord-lle/src/sample_bind_at.rs`, s10 (Finding 2), `clock.rs` (0.9042 passes per tick).
- **Question:** can the fixed 12 tick PREPARE hold (s10, s13) be replaced by time the ARM really spent waiting?

**Model.** The ARM does the PREPARE to GO waits inside one injected timer interrupt, where no DSP runs. With `irq_tick_step` 1 the tick word counts per read in there, so every ARM to DSP store knows how long the interrupt had waited. `Machine::inject_irq` sets `SysBus::irq_t0` (the tick word at entry); a completed message gets `Message::age = tick_t - irq_t0` (0 outside such an interrupt). `BindAtArm::with_irq_delay` feeds the messages to a `DelayLine`, which hands each to the SY `age / AGE_PER_TICK` engine ticks after the tick it was sent, never before an earlier message. Between those ticks `LleEngine` runs the SY passes it owes, so the SY sees PREPARE, the six words and GO in the order and with the spacing the ARM's own wait loops produced, instead of one fixed gap. `with_prepare_hold` and `PREPARE_HOLD_TICKS` are removed (no fallback kept). Tests: `a_message_carries_the_ticks_since_the_interrupt_began` (arm), `irq_delay::tests::*`, `messages_sent_late_in_an_interrupt_wait_for_the_time_it_spent`.

**What the ARM sees.** Nothing new: its wait loops read the tick word and the SPI words (s10), never a DSP result, so the DSPs running does not change what the ARM does. The ARM still reaches GO `0x1C084C` with the same 23 SY messages. What changes is only when the DSPs get them.

**Ages (EMPIRICAL, temporary print in `ready`, `irq_tick_step` 1):** the six state words after PREPARE (`0x1C07CD`) all carry age 14, GO (`0x1C084C`) carries 148: the interrupt waited 134 counts in between, as one block (a `0x9219E` / `0x921AC` / `0x921B2` / `0x92434` / `0x92435` group at 148 follows the 14 group).

**Scale `AGE_PER_TICK` = 12 (EMPIRICAL, one gap).** Python spaces PREPARE and GO 10 SY passes (pass 814 to 824) = 11.06 ticks; 134 / 12 = 11.2 ticks = 10.1 passes. It is a fit to that gap, not a hardware clock: `irq_tick_step` is itself ASSUMED, and the delay now scales with it (a step of 4 would wait four times longer), so the s10 claim that steps 1 to 1000 give the same run no longer holds.

**Results (`sy-key` 2,500 ticks):** host and `sy` `driven` `5e3317cbcd5a9fc1`, peak `3f124f9d`, first frame 586, `posts=314`: bit-identical to the 12 tick hold run (the SY consumes its comm words per pass, so the spacing of the middle words inside the gap does not move a pass). `--matrix` equal: `arm=sb sharc=interp` 67,585 entries, `AudioBus` and 1-thread `ThreadedBus` replays. The model is live, not a no-op: with the scale at 6 / 24 / 48 the first frame moves to 608 / 576 / 570 and the hash changes (peak `3f0fa2ea` at 6, `3f124f9d` at 24 and 48), the same onset-only sensitivity as the hold sweep in s13. Digests are local pins only; the fingerprint now covers the bind tick, the tick step and `AGE_PER_TICK`.

**OQ22 now:** the 12 tick hold is gone; what remains modelled is the entry `e` (writer open), the PCM feed, the `irq_tick_step` clock and the fitted `AGE_PER_TICK`. Open: the ARM reading DSP results during a wait (none today), the level against a `sharc-ref` run, `smp-key`.

## 15. OQ22 on the live run: nothing writes `e`, the step word is the SY's own zero, the one DMA chain moves no entry (2026-12-04)

- **Checked:** 2026-12-04, `sy-key` at 2,500 ticks (and 9,000 for the two store watches), the golden of s14 (base: PR 809 branch, `9eb63f2ee`, not merged) built **without** `BindAtArm::with_pitch_entry` (`FirmwareWorld::build_with(sc, false)`). **Sources:** `crates/nord-lle/tests/sy_pitch_writer.rs` (four tests, store and load watches on the SY core, `Core::watch` / `rwatch`), [dsp-flash-dma-model](dsp-flash-dma-model.md), [sy-pitch-entry-writer](sy-pitch-entry-writer.md). **Question (OQ22):** in a run where the real ARM sends the real SY messages and voice 0 plays, does anything write `DM(0x9354A..0x935E9)` or `DM(0x9242D)`, and from where? **Answered 2026-12-22:** the writer is the voice cores over the SY serial port 3, which this run does not model ([sy-pitch-sport3](sy-pitch-sport3.md)).

| Watch (SY core) | Result | Tag |
|---|---|---|
| Stores into `DM(0x9354A..0x935E9)` (160 words) | 4 stores in 2,500 and in 9,000 ticks, all value 0, `pc 0x1C0C8D`, addresses `0x935E2..0x935E5`: the **source words of the external-port chain** (shape A of D141), written once per run, not entries. Slot 0 `0x9354A` and every other entry word: 0 stores | VERIFIED (`nothing_writes_a_pitch_entry_in_the_live_run`) |
| Stores into the step word `DM(0x9242D)` | one per frame (4,520 in 2,500 ticks, 16,274 in 9,000), all from `pc 0x1C06F7`, all value 0: the SY recomputes `ratio(e) * 0.05 / word` itself every pass and gets 0 from `e` = 0. No outside writer | VERIFIED (`the_step_word_is_recomputed_every_pass_and_stays_zero`) |
| Loads of `e` | `pc 0x1C06A3` reads `DM(0x9354A)` / `0x9354B` in every audio pass from tick 325 (the tick GO is seen, `DM(0x92414)` = `0x1C0851`) on, always 0; the step word is loaded at `pc 0x1C10EE` | VERIFIED (temporary load watch) |
| Offset table `DM(0xB2000..)` | 4,520 loads at `pc 0x1C0B33` (`DM(0xB2028)`) and 4 at `pc 0x1C0C49` (`DM(0xB200C)`), all 0; 0 stores | VERIFIED (temporary watch) |
| External-port DMA | the SY starts it **once**: `DMAC0` written 0 then `0x125` (`pc 0x1C0B44`, `0x1C0B53`), `CPEP0` = `0x1139E5` (`pc 0x1C0B4A`). The golden SY core has no `epchain` model (`periph_for` enables it for the SMP only), so that start moves nothing. Switched on in a probe (`Core::enable_epchain`): 1 chain, 48 TCBs (16 slots x A, X, B), 144 words read from unmapped external memory, 16 written out, **0 hits in `0x93500..0x935A0`**, `e` stays 0. X lands in `DM(0x935D3)` and B in the staging ring `0x93FF7..`; `0x935D3` is inside the 160 words but is a scratch word (index 137), not a slot-0 entry | VERIFIED (`the_sy_starts_one_external_port_chain_and_no_chain_word_lands_in_a_slot_entry`) |
| Output without the stand-in | with the PCM feed of s13 but `e` = 0 the host stays on one level (last 1,000 frames span under 1e-4): no oscillation, the step is 0 | EMPIRICAL (`without_the_entry_the_voice_is_a_dc_level`) |

**Answer for the live run.** Nobody writes `e`: not the SY code, not an ARM message (314 SY messages, none reaches the window), not a DMA the engine runs, and the one DMA the SY starts would not either. Both the SY step and the voice sound depend on `e` and nothing else on the SY side produces it, so the writer sits where the engine has no model: the **content behind the external port**. The chain asks for it in the only place the SY reads sample bytes: bank 2 latch writes (`0x08005900 + 0x10 k`, offset `0x2C80 + 8 k` of the chain, the `DM(0xB2000..)` table gives 0) and bank 3 reads (`0x0C002C80 + 8 k`, 8 words each into `0x93FF7 + 8 k`), 16 slots per start. A value for `e` would have to come from the ARM (a path 1 message with a computed address, none exists in 314) or from a store the SY code makes of data the chain delivers; the 8 word B reads land outside the window, so the second needs a copy loop that no listing shows (D219, D224).

**What a writer would need, and what stays open.** (1) The `DM(0xB2000..)` offset table is 0 and nothing fills it (the ARM sends 0 messages that name it; D176): the chain offset `0x2C80` is the ISR's `off` = table 0 + record word + `0x20`, so a real run has directory data in that table, which is the flash directory lead. (2) The external memory behind banks 2 and 3 (an `epchain` image) would let the live run deliver real sample words instead of the PCM feed. Neither is built; with the chain model on and an empty external memory the run is unchanged (`e` = 0, DC). No candidate writer was found by this run, so OQ22 stays open on the hardware side, with the live-run evidence recorded here. Not run: a longer note list (one note only), key 60 only, the `smp-key` SMP chip, a load watch of the B staging words against the PCM feed.

## 16. Level check against `sharc-ref`: pitch, spectrum and level agree sample for sample once the oracle gets the same messages (2026-12-04)

- **Checked:** 2026-12-04, `sy-key` at 2,500 and 6,000 ticks (host buffer 4,520 and 10,850 frames), v1.66 images, `arm/sample.nsmp4` = Carina Accordion 1 (stand-in, not a hardware level). **Sources:** `tools/arm_dsp_capture.py one` (Acoustic Guitar program, default sample member Carina Accordion 1), `tools/sample_stream_scn.py` (`build_pcm_scenario`), `sharc-ref` pcm run of 65,000 frames, `smp_stream stream` (stroke 11, mono, 21,992 frames at 35,054 Hz), `audio_compare`, a scratch probe test that dumps the host buffer and the SY posts (not committed). **Question:** is the audible `sy-key` output right in level, pitch, onset and length?
- **Reference:** the oracle PCM run of the same sample and key 60 (D150): the SY1SY2 image with the decoded stroke in the ring (x 2^-6, tail `c0` 0.5725, `c1` -0.4275, the words of `RING_C0` / `RING_C1`) and the ARM messages of voice 0.

| Metric (LLE host, 6,000 ticks, against oracle) | Oracle as in `sample_stream_audio.py` (5 voice 0 messages) | Oracle with the 5 extra words the Rust ARM sends |
|---|---|---|
| peak | 0.0078 (LLE +38.0 dB) | 0.6239, equal (+0.00 dB) |
| rms | LLE +37.9 dB | LLE -0.10 dB (-17.62 against -17.52 dBFS; the LLE window starts late) |
| spectrum, 28 octave bands | mean abs 38.00 dB | mean abs 0.06 dB, worst -0.41 dB |
| f0 (autocorrelation) | 261.46 Hz in both | 261.46 Hz in both (note 60 = 261.63 Hz, -1.1 cents of the oracle's own rate) |
| centroid | 2,697 against 2,691 Hz | 2,691.498 against 2,691.498 Hz |
| sample equality at the best shift | n/a | shift 1,382 frames, relative rms error 6.2e-8 (-144 dB), max abs diff 8.4e-8 |

- **The 38 dB is a gain word, not a model error.** The Rust ARM sends, between PREPARE and GO, `DM(0x921AC) = 0x429F1F00` = 79.5605 (+38.01 dB; 79.56 / 64 = 1.243 net on the 2^-6 ring), plus `0x9219E = 0x4000000`, `0x921B2 = 0`, `0x92434 = 0x92435 = 1.0` (s10, 23 messages). `voice0_messages` keeps only voice record addresses, so the oracle never receives them (and the Python capture window holds none of them: the harness stops at PREPARE, s9). Adding the five words to the oracle scenario (and the entry poke at `DM(0x9354A)` like the LLE) closes the gap to the last bit. So the LLE ARM, route and host buffer add no gain and no filtering of their own: SY output equals the SY code fed the same messages and the same ring. The old oracle-versus-native gap of 19.7 to 22.8 dB ([sample-stream-audio](sample-stream-audio.md) s2) contains this missing word (inferred, not rerun there).
- **Onset:** the LLE host buffer has 1,382 silent frames before the voice (32 ms) while the oracle starts at GO; the voice then ramps identically. The delay is the message ages of s14 (PREPARE to GO 134 counts / `AGE_PER_TICK` 12), EMPIRICAL, not a hardware latency. `AGE_PER_TICK` 6 / 24 / 48 moves the first frame and the digest, the peak stays `3f124f9d` at 24 and 48 and `3f0fa2ea` at 6 (s14).
- **Length:** not checked against the end of the sample: 6,000 ticks hold 10,850 of the 27,200 SY frames of the stroke (loop at 21,590 source frames); the overlap matches. The release after the note off (tick 1,562) is not exercised by the comparison window.
- **Not shown:** this is the SY code against itself with a different harness around it. It does not show that 79.56 is the hardware gain (the ARM computes it, the Python run never reached it), that the stand-in sample matches a hardware level, or that FX, master and the SY output stage of the real board add nothing. A hardware clip of a SAMPLE program is still missing ([sample-stream-audio](sample-stream-audio.md) blocker 8).
- **Test:** `sy_key_plays_note_60_once_the_sample_stream_is_fed` now also asserts the host peak is within 0.5 to 0.7 (0.6239 here).

## 17. `smp-key` binds a piano and the SMP chip speaks: a held note on the bus tap, the ring gate closes after about 600 frames (2026-12-04)

- **Checked:** 2026-12-04, local v1.66 images (`C:/tmp/lledir3`), base `main` at PR 804. **Sources:** `crates/nord-lle/src/{piano_bind_at,sound_bind,smp_refill}.rs`, `golden/{fw,run,tap,scenario}.rs`, [piano-sound-load](piano-sound-load.md), [smp-page-refill](smp-page-refill.md), s7 above.
- **Question:** does `smp-key` drive the SMP chip once the ARM has a piano program and a bound `.npno`?

Setup (never committed, D20): `DIR/arm/eeprom-piano.bin` from `tools/make_program_eeprom.py` ("Astoria Grand", `Program/Bank A/Astoria Grand.ns4p`, on `target/oled/eeprom.bin`) and `DIR/arm/piano.npno` = `Piano/Grand/Astoria Grand Lrg 6.1.npno` of the factory backup, whole (148,862,328 bytes: the loader reads the header tables, the SMP flash feed reads the audio pages). `Scenario.piano` names the file; `PianoBindAtArm` calls `ArmHost::bind_piano(npno, entry 1, layer A, arg 0, dsp_ready)` before ARM tick 200 (same tick as the sample bind, ASSUMED; the note is at 312), and `World::smp_flash` gives the same bytes to `LleEngine::bind_smp`. The fingerprint holds the file, the bind tick and a `piano` tag.

Result (2,500 ticks, `lle_golden --scenario smp-key`, ring tap, EMPIRICAL; the final digest with the bus tap is below):

| | before (s7) | piano bound, no flash | piano bound and flash |
|---|---|---|---|
| `smp posts=` | 1,540 (after-pass-2 1,516, last pass 399) | 2,101 (2,077, last pass 1,459) | same |
| `smp` / `host` | silent `7d2d3c8684678c25` | silent `7d2d3c8684678c25` | **driven** `ec6d227ca2cef7b1`, peak `3ed24f02` (0.41), first frame 574, 4,520 frames, no non-finite |

The 561 new posts are the piano key path of `piano-sound-load` s3: the link frame `0x90000000 / 0x03992772`, `0xA0000000 / 0`, then groups of four records (`3F800000, 0, 0, 3F7AB576` = 1.0, 0, 0, 0.9793) at pass 283 (note on, tick 312), and the same groups with `3F7FBB6E` (0.9990) at pass 1,415 to 1,459 (note off, tick 1,562). So the first missing step of s7 (no piano object, ARM sends the SMP no voice) is closed by the bind; the second is the flash: without `bind_smp` the voice has no pages and the stream is exact zero, with it the chip outputs audio.

What it sounds like with the ring tap: the host buffer is silent to frame 574, peaks 0.407 in frames 500 to 1,000, 0.033 in the next 500 and is zero afterwards, although the key is held to tick 1,562.

**Where the signal stops (EMPIRICAL, temporary probes of one run, 2,500 ticks, removed again):**

| Step | Evidence | Verdict |
|---|---|---|
| Messages after the note | 3 descriptors (strokes 513 and 502 at note on, 162,532 and 153,593 frames, stroke 523 at the release); `refill desc=3 law_ok=3 placed=1 bad=0` (the second file index is the first again) | not the gap |
| Flash feed | SMP flash `outside=0`; header reads 2, data reads grow by 256 words about every 100 ticks (515 at tick 350, 2,822 at 950, 8,972 at the end) | not the gap: later pages are served |
| Voice | record counter `0x79` (tick 400) to `0x22a` (tick 700), gain words `3f800000`, `3eebe694` falling to `3eeb2518` slowly; stream ring `DM(0x96000)` 512 of 512 words non-zero and different at ticks 340, 400, 700 and 1,200 | voice and data run on |
| Pace (D205) | `pace 1` from ISR call 80, 120, 200, 400 and 560 (a temporary env switch in `feed_fifo`; the whole boot needs `unpaced`, pace 1 from the start stops at `interrupt 17 not finished`, pc `0x1c0f4f`): the onset moves (first frame 2,070 to 664), the shape does not (peak 0.02 to 0.04, zero within 600 frames) | not the cause |
| Ring half | `other_half`: silent | not the cause |
| Post stage ring `DM(0xB2000..)` | holds 0.35 to 0.4 at tick 400, 0.004 at tick 700 | the ring gate has closed |
| Bus pair `DM(0x9404E)` | non-zero and swinging at every probe from tick 320 to 880 (for example `f99404b5`, `fd6e8744`) | the voice carries the note |

**First step where the signal stops: the SMP post stage gate**, as in the Python runs ([smp-bus-tap](smp-bus-tap.md) s1 and s4: ring alive 106 to 2,316 frames, then zero, bus holds the note). It is not the pace, the refill, the flash or the data. **What closes it (EMPIRICAL, store watch on the SMP core and a drop experiment, 2,500 ticks, 2026-12-04).** Not `DM(0xB2031)` / `DM(0xB2032)`: those are one-shot trigger flags, written 1 by the FIFO consumer (`pc 0x1C05EA`, the ARM messages at passes 46, 53, 60, 67, 180) and cleared at once by `pc 0x1C0903`; both read 0 from tick 60 on, while the ring is alive. The gates are the four words the ARM writes `1.0` at pass 0 and `0.0` after the note: comm 4 path 1 posts `0x9403E` (pass 377), `0x94042` (385), `0x94046` (392) and `0x9404A` (399), about 18 ticks after the note on (tick 312). The post stage fades its gain with `0.99 state + 0.01 gate` per interrupt ([piano-bus-convention](piano-bus-convention.md) s2b, time constant 100 interrupts), which gives the ring a few hundred frames of life: the burst seen above. **Proof:** dropping exactly these four posts (a temporary filter in the ARM host, 2,101 posts become 2,097) and reading the ring with no bus tap gives the same held level (0.41 per 250 frames, then 1.05 to 1.19 after the key up, peak `3f996ab3`). The same ARM writes appear in [a52-library-bind](a52-library-bind.md) (`0xC001FFE4` called from `0xC00ABBF8`, `0xC00ABC08`, `0xC00ABC18`, `0xC00ABBE8` inside the dispatcher `0xC00ABA1C`, four objects with states `0x18`, `0x15`, `0x12`, `0x0F`), where a gate write alone gave output. So the ARM closes its own gate: a state transition of the piano layer objects that the real unit does not make (or makes later: the Python ring held 106 to 2,316 frames). What moves those objects to state 0 is the open step: a model input the ARM waits for (the ASSUMED GPIO and status ready hooks of `bind_library`, a DSP reply, a timer), not decoded. Not compared with a Python run here (`arm_dsp_live.py --piano-bind` was not run, so whether its ARM writes the same zeros is unknown).

**Pitch (EMPIRICAL, not met).** The held signal (frames 700 to 2,700, ring read with the gate open) has no clear period: the largest normalised autocorrelation over lags 20 to 400 frames is 0.08 (lag 31), and 0.07 at lag 225, where note 60 at 44.1 kHz would give about 169. It reads as noise-like, so the level and the "held note" are evidence of a running voice, not of a piano tone. Next: compare the voice output with the decode of the same stroke (`tools/smp_voice_replay.py`) before trusting the stream.

**Stand-in (ASSUMED, `golden/fw.rs::SMP_BUS_TAP`):** a piano scenario reads the SMP chip from the bus pair `DM(0x9404E)` instead of the ring (`BusNode::set_bus_tap`, `BusTap`, integer words times `2^-29`; the replay nodes get the same tap, the fingerprint names it). Result (2,500 ticks): `smp posts=2101 after-pass-2=2077 last-pass=1459`, `smp` and `host` **driven**, hash `2090e28e5c7ed8a2`, peak `3f996b28` (1.20), first frame 574. Peak per 250 frames: 0, 0, 0.409, 0.412, 0.410, 0.409, 0.405, 0.410, 0.407, 0.409, 0.408, then 1.05 to 1.19 after the key up (tick 1,562) and falling to 0.73: a held note, and a release voice about 8.5 dB louder, as [smp-bus-tap](smp-bus-tap.md) s5 measures (+6.9 dB). Pitch is not checked: the strongest lines of a 2,048 frame window are at 0.0156 and 0.0215 cycles per frame, not a clean series of 0.0059 (note 60); the Python notes carry the same open item ([smp-page-refill](smp-page-refill.md) s4). The level is not a parity claim either (one layer's bus, ASSUMED layer A of this program, velocity 100).

`--matrix` (2,500 ticks, with the bus tap): `arm=sb sharc=interp` equal (64,602 superblock entries), `uop` rows `SKIPPED` (SMP has no uop path), `AudioBus` and `ThreadedBus` (1 thread) replays equal, and three runs give the same digest. The replays were `DIFFERS` (silent) until `Replay::with_flash` ran the same `SmpRefill` watcher over the replayed posts: the refill writes into the core outside the message stream, and the rows only equal the engine when those writes happen at the same posts (test `a_replay_with_a_flash_places_the_file_at_the_descriptor`). This closes the follow-up "engine-side core writes are not replayed" for the SMP refill (the only engine-side core writer).

**OQ49 now:** the bind is still the harness's stand-in (the caller triggers load and select), not a firmware event; the golden shows a bound piano produces the key path posts and, with the flash, audio. What event makes the firmware itself bind on a recall stays open.
## 18. The chain delivers the real packed stream, the SY unpacker still does not decode it to the note (2026-12-04)

- **Checked:** 2026-12-04, `sy-key` at 2,500 ticks, stand-in `e` on (s12), PCM feed and synthetic staging fill **off**. **Sources:** `FirmwareWorld::build_chain_stream`, `BusNode::set_chain_stream` (`SyNode`: epchain model on, image loaded, `SyModel::staging_refill` off, PCM feeds cleared), `sample_pcm::stream_words`, `crates/nord-lle/tests/sy_chain_stream.rs`, [dsp-flash-dma-model](dsp-flash-dma-model.md), [sample-stream-audio](sample-stream-audio.md). **Question:** if the external memory behind bank 3 holds the packed stream of the played note, does the SY's own chain feed its unpacker correctly, and does that replace the PCM feed (D150)?

**Image (ASSUMED layout, data only, built at run time from the bound `.nsmp4`, nothing committed):** the `\0stk` payload of the stroke for key 60 after its 0x44 byte header and zero padding, as big endian words (8,026 words for Carina Accordion 1), at external word address `0x0C00_2C80`. The address is the first B read of the live chain (s15: `off` = `0x2C80`; the ISR forms `off` from the table `DM(0xB2000..)` = 0, a record word and 0x20), so the stream starts where the SY first asks. A byte swapped image gives large low frequency garbage, so big endian is right.

| Measure | Result | Tag |
|---|---|---|
| Delivery order | the B transfers read `0x0C002C80 + 8 n` for n = 0, 1, 2, ... without a gap (168 in 2,500 ticks, 39 chains) into staging slot `n mod 16` (`0x93FF7 + 8 slot`); the only unmapped reads are the one X word per slot | VERIFIED (`the_chain_reads_the_stream_in_order_and_fills_the_staging_buffer`) |
| Staging content | at tick 330 each 8 word slot is an aligned run of the stream and slot 0 is stream words 128..136: the SY has already consumed block 1 and the chain refills slot by slot as the unpacker advances | VERIFIED (same test) |
| Run | voice 0 reaches `0x1C0851`, no trap, first frame 586, host min/max -0.21 / 0.23 | EMPIRICAL (temporary probe) |
| Spectrum (DFT 4,096 frames from frame 686) | broad, strongest bins 980 / 982 / 978 Hz at a third of the bin height the PCM feed run has at 261 Hz; **no 261.6 Hz component**. The ring words at tick 326 to 340 are about 1e-3 (`0x3a77..`) where the decoded stroke starts at 1e-6 (ring from `ring_pcm`) and do not move for 15 ticks | EMPIRICAL (temporary probe) |

**Answer.** The mechanics the SY needs are present and correct: its own chain asks for the stream in order and the staging buffer holds the real words. The unpacker's output is still not the decoded stroke, so the D112 desync is **not** a delivery artifact (not the synthetic fill, not the word order, not the slot refill order). The PCM feed (D150, s13) therefore stays the default, and this path is opt-in (`build_chain_stream`, no golden scenario uses it).

**Open (the cause of the desync; answered in s20: the image was 7 words early):** the unpacker state, not the data: the scan pointer `DM(0x95C69)`, the pointer table `DM(0x95C7C..)` and the header decode of the first block (`0x00B80027`: `ns` 0x27, selector 0, 2 bit packing) against `decode_nsmp_stk_payload`; `rec+0x10` credit and `rec+0x2B` phase seen at tick 326 (`0x60` credit, ring frame 0). Not run: the Python oracle `stream` mode against this exact staging image, an unpacker trace of block 1.

## 19. Where banks 2 and 3 and `DM(0xB2000..)` come from: pages of a file image, a page table nobody writes (2026-12-04)

- **Checked:** 2026-12-04, `sy-key` at 9,000 ticks, `build_chain_stream` (s18), message log, load and store watches on the SY core. **Sources:** SY1SY2 listing `0x1C0BF9..0x1C0CA7` (chain builder) and `0x1C08DB..0x1C09A8` (ARM claimed read service), `crates/nord-lle/tests/sy_bank_pages.rs`, [sy-flash-bus-hunt](sy-flash-bus-hunt.md), [dsp-flash-dma-model](dsp-flash-dma-model.md), [arm-dsp-capture](arm-dsp-capture.md). **Question (peer, OQ22):** which flash, AMI or DMA read supplies the bank 2 / 3 content and the `DM(0xB2000..)` directory, what loads them, and what would have to be modelled to give `e` for real?

| Fact | Result | Tag |
|---|---|---|
| The record words `DM(0x9240A..0x9240F)` | **A (page, position) triple, not opaque counts.** The ARM sends start `(12, 0x2C60)`, loop start `(13, 0xB40)`, loop end `(13, 0xBE0)` for the golden note, and `DM(0x92413)` = 7. This corrects [arm-dsp-capture](arm-dsp-capture.md) s2 ("no message carries a flash page") | VERIFIED (message log) |
| Chain builder `0x1C0C2D..0x1C0C70` | per slot: `position += 0x20`; at `position == 0x3FE0` the page counter steps and the position resets; `off = DM(0xB2000 + page) + position + 0x20`; bank 2 latch `0x0800_0000 + 2 * off`, bank 3 read `0x0C00_0000 + off`. A page is 0x3FE0 data words behind a 0x20 word gap, 0x4000 words apart in the identity table | VERIFIED (listing; live: the read address leaves page 12 after 4,992 words, `0x0C003FF8 -> 0x0C000020` with the table at 0, then loops between `(13, 0xB40)` and `(13, 0xBE0)`) |
| `DM(0xB2000 + page)` | a **page table** (logical page to physical page base, 0x4000 entries = the 0x4000 of the ARM descriptor `0xC0444E4C`). It is read at the page of each pair (`0xB200C`, `0xB200D`) and never written in 9,000 ticks (0 stores); the boot sends the SY 0 words into it | VERIFIED (`sy_bank_pages.rs`, [sy-flash-bus-hunt](sy-flash-bus-hunt.md) s1) |
| Where the start pair comes from | the ARM adds the stroke's offset in the file to the file's start word: `12 * 0x3FE0 + 0x2C60 = 207,584` is within 14 words after the first packed stream word of the stroke in the `.nsmp4` (file word 207,570), with the bind stand-in's directory start 0. So **logical flash word = file word index**, the pages are the sample file stored in order, and the ARM (its FFS directory entry) fixes where a file starts | EMPIRICAL (test part 4); the 14 word gap is unexplained |
| The flash read service `0x1C08DB` | the ARM claims the bus (`DM(0x93DF6)`), writes an address to `DM(0xB6000)` and a count to `DM(0xB6001)`; the DSP DMAs flash words (same latch / window pair) into the staging buffer `0x93FF7`, which the ARM reads back over the SPI return path (D147). This is how the ARM sees the flash directory and page headers; it never runs in the harness | VERIFIED (listing); role of the readback ASSUMED |

**Answer.**
1. **Content of bank 3:** the sample library files, stored in order in a parallel flash behind the three AMI windows, in pages of 0x3FE0 data words with a 0x20 word header (the header content is not read by the SY; ASSUMED the ARM's flash file system uses it for the page chain). Sources on hardware: the library install (the ARM writes the flash through the DSP with the bus routines of s15's D176 note, `0xC004AD04` family). The harness has no such flash, so every bank 3 read is unmapped unless a model supplies it (s18).
2. **The page table:** the SY reads it and no SY code, DMA or ARM message writes it in any run; its size matches the ARM descriptor of the flash block download. The likely writer is the ARM's flash file system after it reads the page headers through the read service (the stubbed `0xC0240548` / "FFS Flash", "SampLib" boot path of D176 s4), but that is **not shown**: no ARM store, literal or message names `0xB2000 + page`. With the table at 0 every page aliases to physical page 0, so a sample longer than one page (this one crosses at 4,992 words) reads page 0 again.
3. **`e`:** none of these paths delivers it. The packed stream carries block headers and residuals only (D112), the page table and the directory are addresses, the chain's destinations are the staging ring and `0x935D3`. So the answer to "what to model to fill `e` for real" is: nothing found so far; a flash model supplies the **sample data and the page table** (the content `e` is then still the stand-in).

**Modelled now (ASSUMED, opt-in `build_chain_stream`):** `SyNode::set_chain_stream(logical_start, words)` lays the stream in pages (`epchain::load_pages`, `PAGE_DATA` / `PAGE_HEADER` / `PAGE_STRIDE`) at the ARM's start word (`CHAIN_STREAM_START`) and writes an identity page table (`DM(0xB2000 + p) = p * 0x4000`). With it the chain no longer wraps to physical page 0 at the page end (test: page 13 starts at `table[13] + 0x20`, and the page crossing is mapped). The unpacker still does not decode the note (s18).

**What would have to be modelled for the real thing:** (a) the flash device behind banks 1 to 3 with its latch, command and CFI behaviour (the boot probe writes `0xF0` / `0x98`), (b) the ARM flash file system running on it (SPI block download and master transfer are stubs today), so its directory, page headers and page table writes happen by themselves, (c) the unpacker state of s18. (a) and (b) need a flash image of the sample library, local only (D20, D128); this repository can build one at run time from the bound `.nsmp4` (as above) but not ship it. Open: who writes the page table, the 14 word start gap, the 0x20 word page header content, `DM(0xB2028)` (read once per pass at `pc 0x1C0B33`, always 0, not traced).

## 20. The D112 desync is the image alignment: the SY's read pointer starts 7 words into the first slot, and then it decodes the note (2026-12-04)

- **Checked:** 2026-12-04, `sy-key`, `build_chain_stream` (s18), store watches on the SY record `0x92400`, local images (`NS4_LLE_DIR`). **Sources:** SY1SY2 listing `0x1C07CD..0x1C07E8` (voice start), `0x1C11AC..0x1C1300` (scheduler, header decode), `crates/nord-lle/tests/sy_unpacker.rs`, `crates/nord-core/src/cbin/sample.rs` (`decode_nsmp_stk_payload`), [sy-pitch-entry-writer](sy-pitch-entry-writer.md) s7, s8. **Question:** why does the unpacker not decode the stream its own chain delivers (s18), and is it our model or firmware?

| Fact | Result | Tag |
|---|---|---|
| First divergence | At the first unpack call (tick 315) the staging buffer holds stream words 0..127 in order (the chain is right), but the unpacker reads its first header from `0x93FFE`, **buffer word 7**, which is mid residual data of block 1. It decodes `0x605B544F` as a header (13 bit residuals, long length) and plays noise at 1e-3 | VERIFIED (probe: store watch on `rec + 0x1C`, snapshot of the buffer before the first call) |
| Where 7 comes from | `pc 0x1C07D6`: `DM(rec + 0x1C) = DM(rec + 0x2F) + DM(rec + 0x13)` = `0x93FF7 + 7`. `DM(0x92413) = 7` is an ARM note-on message word (s19, [sy-pitch-entry-writer](sy-pitch-entry-writer.md) s7 `rec + 0x13 = 7`). So the ARM names a start word (page, position, 8 word aligned: `0x2C60`) **and** the offset of the first header inside the first 8 word slot | VERIFIED (`the_read_pointer_starts_seven_words_into_the_first_slot`) |
| Fix | The image puts the stream at `CHAIN_STREAM_START + CHAIN_BLOCK_OFFSET` (7 zero words before it, `fw::chain_image`). Then the ring `DM(0xC0000 + 2 f)` equals `ring_pcm` (decoded stroke through the tail 1-pole, `c0 = 0x3F128F5C`, `c1 = 0xBEDAE148`): max error 1.5e-11 for the first 39 frames, 2.9e-11 at 135, 9.3e-10 at 3,207 frames (100 chunks, 2,447 ticks, temporary probe); the test asserts < 1e-8 for 24 chunks (775 frames) | VERIFIED (`the_unpacker_decodes_the_chain_stream_to_the_note`; negative control `the_stream_at_the_bare_start_word_is_not_decoded`: error > 1e-4 at chunk 1) |
| Block length (D112 "cause open") | Not a problem: the first block has `ns` = 39 and the first unpack call writes **39** frames (`DM(0x92426)` = `0xC004E`), every later call 32; blocks of 64 take two calls. The ring is `32 n + 7` frames after n calls. The earlier "desync at the 9 bit block" was the same misalignment (the real stream, `.nsmp4` words as read) | VERIFIED (ring write pointer per call, then equality with the reference decoder) |
| Host audio | with the aligned image the chain fed run equals the PCM feed run (`build_with(sc, true)`): first frame 586, same top five bins (1,436 / 288 / 576 / 1,144 / 2,012 Hz at 4 Hz steps), relative difference of the 261.6 Hz bin 1.4e-8, peak 0.5715 | EMPIRICAL (temporary probe, DFT 3,834 frames) |
| Consumption speed | decoded correctly the SY eats about 11 words per 32 frames: the chain reaches page 13 only after about 8,000 ticks, 8 times later than with the desynced run (`sy_bank_pages.rs` keeps the bare start word layout to reach it in 9,000 ticks) | VERIFIED (`sy_bank_pages.rs`) |

**Answer.** The cause is in our image, not in firmware and not in the unpacker state: the scan pointer, pointer table, credit and phase words are fine (the unpacker ran the whole stream to 3,207 frames without a trap). The packed stream must start at the word the ARM names **plus** `DM(0x92413)` (7). What was wrong in s18 was the layout assumption "the stream starts where the SY first asks"; the SY asks for the 8 word aligned slot and starts reading 7 words in. The start at stream word 14 (trap `0x1C12DD`) is the same fact seen from the other side: the pointer then lands 21 words into the stream, not on a header.

**Open (for the flash and FFS model, not this model):** the ARM's start `S` = file word 207,584 for the first packed word at file word 207,570, and the SY needs its first header at `S + 7` = 207,591, i.e. 21 words (84 bytes) later than the `.nsmp4` file index. So the logical flash word of the file's word `w` is `w + 21` relative to the ARM's start arithmetic with the bind stand-in's directory start 0. ASSUMED: the FFS entry of a file carries an 84 byte header ahead of the file data (the stand-in's directory start 0 then points at that header). The flash session has to give this value; it is the 14 word gap of s19 explained to the extent that the 7 word pointer offset plus the 21 word header are both needed. The writer of `e` stays open (OQ22).

**Consequence.** The chain fed stream now reproduces the PCM feed run (D150). It stays opt-in: the PCM feed is the golden default until the flash device supplies the stream by itself; switching the default would change no audio (the table above) but removes the stand-in the other scenarios compare against.

## 21. A flash device behind the AMI windows: the ARM's own FFS init runs and uploads the page tables itself (2026-12-04)

- **Checked:** 2026-12-04, Rust ARM boot with `FlashDevice` behind chips 3 (SY) and 4 (SMP), real device-port stores captured (`Bus::capture_real_ports`), no `sample_bind.rs` stand-in. **Sources:** `crates/nord-arm/src/machine/flash_dev.rs`, `dsp_return.rs`, `crates/nord-lle/tests/sy_flash_ffs.rs`, ARM listing `0xC0023588` (flash probe), `0xC0098600` (CFI driver), `0xC0247F50` (init fail), [sy-flash-bus-hunt](sy-flash-bus-hunt.md), s19. **Question (peer, OQ22):** with a flash behind the three windows, does the ARM's FFS write `DM(0xB2000 + page)` and the (page, position) pairs itself?

| Fact | Result | Tag |
|---|---|---|
| Device ports | the Rust boot dropped the real port stores (`0x6200_000C` SY, `0x6200_0010` SMP, `0x6200_401C/4014/4018`), so the flash conversation never reached the DSP model; opt-in `capture_real_ports` turns them into messages. Messages are grouped on a 2^18 cap, flash bus stores of chips with a device are consumed and dropped (`DspReturn::compact`) | VERIFIED (unit test `real_port_stores_become_messages_only_when_the_capture_is_on`) |
| Command set | the boot writes `0xF0`, `0x98`, `0xAA`, `0x55`, `0x90` and nothing else (no erase, no program) on both chips | VERIFIED (test `the_driver_only_uses_reset_query_and_autoselect_commands_and_scans_block_headers`) |
| Autoselect and CFI | the probe `0xC0023588` accepts manufacturer `0x01`, device `0x7E` and family byte `0x22` (offset `0xE`) with `1` at offset `0xF`; any other family selects the unsupported class and prints "Sample Flash Error / Init fail" (`0xC0247F50`). CFI words are read at index `(i & 15) \| (lane << 4) \| ((i & !15) << shift)` with shift 2 (SY) and 3 (SMP) | VERIFIED by run for the accepted combination; the real chip's ids ASSUMED (first accepted set) |
| Geometry | the driver sizes both chips from the CFI table; the FFS then scans the first two words of every erase block (stride `0x8000` words SY, `0x10000` SMP) | VERIFIED (test) |
| Boot | reaches the main loop `0xC00A0248` at 407,825,677 instructions; the init fail is not hit; the ARM reads the flash through the SPI readN `0xC0066E64` only, **0** uses of the DSP read service `0x1C08DB` (`served` = 0) | VERIFIED (test) |
| SY page table | the ARM sends `DM(0xB2000 + p) = p * 0x4000` for p = 0..8191 from pc `0xC01D0DA8` (store wrapper over the generic table upload `0xC0050338`) | VERIFIED (test) |
| SMP directory | `DM(0xB237B + k) = 0x80 + k * 0x10000` for k = 0..8079, then entry 8080 is `0x3F200080` and the run continues linear; 8192 stores from pc `0xC02242B4`. The `SmpFlash` model's linear `65408 * i` does not match | VERIFIED (test); meaning of the jump ASSUMED (second region) |
| Pairs `DM(0x9240A..0x9240F)` | **not sent**: with erased flash the FFS mounts no file, so no sample is selected | VERIFIED (test) |

**Answer.**
1. **Who writes the page table:** the ARM, by port messages from its flash file system init (`0xC01D0DA8`), not the SY read service and not the SY itself. The values on an erased flash are the identity table with stride `0x4000`, so the stand-in of s19 (`PAGE_STRIDE`) is **VERIFIED** for that case. This closes the "nobody writes it" half of OQ22.
2. **The pairs and the directory:** not reached. The FFS finds no files in an erased flash, so nothing selects a sample and no (page, position) pair is sent. What stops it is the **image**, not a device or a stub: block headers, file directory and the checksum layer (`0xC0097B04`) of the FFS format are undecoded, so a run-time image built from the bound `.nsmp4` cannot yet be made mountable. How far it got: flash detection, CFI sizing, block header scan, both table uploads.
3. **`spi_download_block` `0xC0240548`** is a DSP boot kernel handshake, not flash; it stays stubbed and is not on this path.
4. **Header content (ASSUMED, chosen):** pages are `0x3FE0` data words behind a `0x20` word header; the model's array is erased (`0xFFFF`) apart from words set by a loader. Nothing reads the header content yet.
5. **`e`:** unchanged, still the stand-in; no path found here writes it.

**Open:** the FFS block header and directory format (decode `0xC0097B04` and the block scan), a mountable image built at run time from the `.nsmp4` (local only, D20, D128), then the (page, position) pairs and a read through the SY with real page headers.

## 22. What zeroes the SMP post stage gates: a boot settle job of the four piano core objects, at fixed ARM ticks, not the note or the bind (2026-12-05)

- **Checked:** 2026-12-05, `smp-key` (and `idle`, `pno-key`, `sy-key`), local v1.66 images, base `main` at PR 820. **Sources:** ARM listing `0xC00ABA1C` (job dispatcher), `0xC001FFE4` (DSP store helper), `0xC00A0248..0xC00A03F8` (event loop), `0xC0052AA4` (ring pop), [a52-library-bind](a52-library-bind.md) s6, s17 above. Measured with temporary probes (`Hook::CaptureCall` at the entries, a `RegTrace` window on the object), removed again; nothing in the repository changed except this note.
- **Question:** what moves the ARM piano layer objects to the state that writes `0.0` to `0x9403E`, `0x94042`, `0x94046`, `0x9404A`, so a model can keep the SMP post stage open?

| Fact | Result | Tag |
|---|---|---|
| Who writes | the dispatcher `0xC00ABA1C` runs on four job objects `0x90C04470`, `0x90C1BB30`, `0x90C331F0`, `0x90C4A8B0` (stride `0x176C0` = the piano core stride of `sound_bind`). Each runs its layer case: `[obj+0x4C]` 1, 2, 3, 0 gives the helper call with `0.0` for `0x9403E`, `0x94042`, `0x94046`, `0x9404A` (call sites `0xC00ABBF8`, `BC08`, `BC18`, `BBE8`) and sets `[obj+0xC]` 1 then 2 (the constructor `0xC00ABF00` left 3) | EMPIRICAL (one run each, `CaptureCall`, `RegTrace`) |
| When | `smp-key`: ARM ticks 419, 427, 435, 443 (490 in a 700 tick run with other timing of the same boot). `idle` and `pno-key`: identical 419/427/435/443. `sy-key` (other program): 315, 323, 339, 347. So the time follows the **stored program**, nothing else | EMPIRICAL |
| What it does not depend on | the note: `--ticks 1600` (note at 200), 2,500 (312), 4,000 (500) all give 419..443; the piano bind: `PIANO_BIND_TICK` 0, 100, 200, 300 and 600 give the same four ticks (bind 600 adds one more run at tick 1,690, not examined); the DSP ready hooks (installed only at the bind) | EMPIRICAL |
| How it is reached | by the ARM event loop `0xC00A0248`: a pop from a ring of function pointers (`0xC0052AA4`, queue `0x9003DA00`, 256 entries, a fixed periodic schedule of three addresses `0x800002A8`, `0xC009B8A8`, `0xC009B864`; no store to it after the boot), the objects' enable byte `[obj+8]` and `[obj+0x10]` = 0 | EMPIRICAL (partial) |

**Reading.** The zeros are the ARM's own post-recall settle sequence, so the gate is closed by the firmware **before** any note and the piano gets no `1.0` afterwards in this run. On the real unit the same sequence ends with sound, so something re-opens the gates (or the sequence is meant to run before the first key and the opening write comes from an event this run never has). The 1.0 writes known so far are the program edit ids `Edt_Pno_kPosStatus` and friends (always `1.0`, [arm-organ-messages](arm-organ-messages.md)) and the boot log's pass 0 posts. Not shown: what posts the event that makes these four objects run at tick 419 (the dispatcher's own caller chain is the ring pop, whose entries never change), and what sends the `1.0` back. Candidates: a program-edit handler run on a panel event or a program change (a `PanelEvent` was not tried), the sample flash mount of s21 (the FFS finds no files, so the sound-library path that would also load and select the piano is not reached: OQ49 and the zeros may be the same missing step), a DSP reply.

**Follow-up (2026-12-05, same section, three steps of the peer's list).** Temporary probes (store census of the four objects from the boot, `Hook::CaptureCall` on the helper and the object methods, a guest call of an object method, a guest call of the edit dispatch `0xC00CC4F0` on the piano clients), all removed again; commands `lle_golden --scenario smp-key --ticks 4000 [--wav DIR]` with the local pins and `NS4_LLE_DIR`.

| Step | Result | Tag |
|---|---|---|
| 1. Writers of `[obj+0x4C]` and the object state | `[obj+0x4C]` (layer index 0, 1, 2, 3 for the four objects) has **one** writer, the constructor `0xC00C126C` during the boot; nothing writes it later. `[obj+0xC]` is 3 from `0xC00ABF00` (ticks 51, 59, 67, 75: it starts the object's timer `[obj+0x2C]`, id kept at `[obj+0x30]` by `0xC009D1DC`, delay 15 or `[obj+0x14] + 15`), then 1 (`0xC00ABAC0`) and 2 (`0xC00ABB14`) when the timer fires. So the zero writes are a **timer expiry**, armed at boot, and the 1.0 that precede them are the boot's own: `0xC001FFE4` is called with `0x800000` (1.0) for the four gates at `0xC00C1678..0xC00C16A8` before tick 0, with `0` from `0xC00ABBEC..0xC00ABC1C` at ticks 418, 426, 434, 442 | VERIFIED (runs, probes) |
| The object class | vtable `0xC02B06DC`: slot `+0x30` = `0xC00B38D8` "start" (writes 1.0 through `0xC021C0A4` or the helper, re-arms the timer with `[+0x14] + 15`, or 5 while `[+0x10]` is set), `+0x38` = `0xC00ABF48` "hold" (`[+0x10] = 1`), `+0x3C` = `0xC00ABC44` "release" (`[+0x10] = 0`, then the dispatcher's off write once the timer fires). The class event handler `0xC00A57D0` (class word `[ev+4]` 2 or 3) goes to `0xC00A5270`: event type 12 calls slot `+0x30`, type 16 calls slot `+0x38` with 0 (jump table `0xC00A529C`, disassembly) | VERIFIED (disassembly, vtable read); the event names ASSUMED |
| Who calls them | **nobody in 700 to 1,200 ticks, key included**: `CaptureCall` on `0xC00B38D8`, `0xC00ABF48`, `0xC00ABC44`, `0xC00ABD54` and `0xC00A57D0` records no call. The note reaches the piano layer in other ways (gate words `0x94086..0x9408D`, tick 234 at note 200) but not these four objects. Whoever delivers the type 12 event to them is the missing piece | VERIFIED (run) |
| 2. Mechanism proof | a guest call of `0xC00B38D8` on `0x90C04470` at tick 450 makes the helper write `0x9403E` = 1.0 and arms a timer (id `0x1F0`), so the open path of the object is the one read above (ASSUMED stand-in, not the firmware's trigger). The edit dispatch `0xC00CC4F0(store, 0, 0x152, &1)` on piano clients 2 and 3 (`Edt_Pno_kPosStatus`) at tick 520 posts `DM(0x9403E) = 1.0` (client 2) and `DM(0x94046) = 1.0` (client 3) on comm 4 path 1, as [arm-organ-messages](arm-organ-messages.md) s10.3 lists | VERIFIED (run) |
| Audio, `--ticks 4000` (note 60 on at tick 500, off at 2,500), SMP chip, 250 frame peaks | no tap, no edit: 0.054, 0.032, 0.002, then 0 (the fading tail of the closed gates, not an open ring); no tap + edit at 520: 0.18, 0.34, 0.33, 0.30, 0.26, 0.04, 0.003, then 0; with `SMP_BUS_TAP`: 0.41 flat to the note off, then 1.19 decaying. So the edit reopens the gate and the voice sounds for about 1,000 frames, but it **does not hold**: the SMP's own posts also stop (`last-pass` 913 against 2305: no note-off post at tick 2,500, cause not found; a side effect of the injected call is possible, not excluded) | VERIFIED (run, peaks); cause of the early end open |
| Pitch against note 60 (261.6 Hz series) | **not met**: in frames 1,000 to 1,900 (sample rate 43,402 Hz) both the tap and the edit runs peak at 12.0, 12.7, 14.4 and 16.6 kHz, the same lines in both; no line near 261.6 Hz or its multiples. The sound is high frequency noise like, so the data the SMP reads (pages, positions, `e`) is not right yet; the gate is not the only gap | VERIFIED (FFT of the run output) |
| 3. Flash mount (PR 818) as load and select trigger | not run: the FFS of s21 mounts no file from an erased flash, and a mountable image needs the undecoded FFS block header, directory and checksum layer (s21 Open). Nothing to test before that; the piano library load and select (OQ49) stay stand-in only | VERIFIED (s21), step blocked |

**Decision.** `SMP_BUS_TAP` stays and is not demoted: the edit injection reopens a gate for about 1,000 frames and the pitch is wrong with both. The best next probes are (a) what delivers event type 12 to the four objects (the broadcaster of `0xC00A5270`'s event; a program recall that the ARM runs after the piano is loaded, not before), (b) why the SMP's posts stop after the edit run's note on, (c) the FFS image format.

**Decision for the golden:** nothing changes. `SMP_BUS_TAP` stays the only way to hear the held note; no model that keeps the gate open exists.

**Smallest next steps:** (1) after tick 443 inject `Edt_Pno_kPosStatus` through `ArmHost::panel` or the ARM message path and look for `1.0` posts to `0x9403E` and the ring staying open (an ASSUMED stand-in until the firmware path is found); (2) watch `[obj+0x4C]` writers with the store trace started before the boot (the first run only saw writes after tick 0); (3) the s21 flash mount, which may make the ARM load and select the piano itself.
## 23. What the ARM's flash layer does with the block headers: a sorted block table, not yet a mountable image (2026-12-05)

- **Checked:** 2026-12-05, Rust boot with `FlashDevice` (s21), static listing of `0xC0051094` (block scan), `0xC005083C` / `0xC0050958` (sort and run search), `0xC0097B04` (byte sum over sector reads), `0xC00991F4` / `0xC0097A70` (sector reader layers), a stack walk taken at the first scan read. **Question (peer):** which header bytes make the ARM mount a file, so a run-time image from the `.nsmp4` can feed the SY?

| Fact | Result | Tag |
|---|---|---|
| Scan shape | pass 1 reads halfwords at flash words `b * 0x8000` and `+ 1` for b = 0..8191 (blocks of 0x8000 words, in order); pass 2 reads word `b * 0x8000 + 0x40` for b = 0..8187. Nothing else on erased flash | VERIFIED (test `the_block_scan_reads_words_0_and_1_then_word_0x40_of_8188_of_the_8192_blocks_of_0x8000_words`) |
| Block record | `0xC0051094` stores per block: first halfword `h0` at `[rec + 4]`, second `h1` at `[rec + 2]`, the 32 bit key `h0 << 16 or h1` at `[rec + 0xC]`; a block whose `h0` is `0xFFFF` counts as free (`[obj + 0x18]`), `h0` = 0 as class A (`[obj + 0x10]`), any other `h0` as in use (`[obj + 0x14]`); `h0 = 0xFFFF` with `h1` not `0xFFFF` is treated as a torn header | VERIFIED (listing `0xC0051094..0xC00514FC`); the meaning of the classes ASSUMED (free / obsolete / live) |
| After the scan | the block records are sorted by the key (insertion sort over `[rec + 0xC]`, `0xC005083C`), then a run search compares `(h0 >> shift) & mask` of neighbours up to a group size `[obj + 0xC]` (`0xC0051504`). So the table the ARM uploads (s21) is a function of the headers; on erased flash all blocks are free and the order is the identity | VERIFIED (listing); group size and shift constants not read |
| One live block | setting block 0 to `h0 = 1, h1 = 1` changes the reads (block 0 is not read again at `+0x40`, three reads more from `0xC004B634`) and nothing else: same 8192 table stores, no pair | VERIFIED (temporary probe, not kept) |
| Sector layer | `0xC00991F4` splits a byte range into sectors of `[obj + 0xC]` bytes and calls the device read; `0xC0097B04` is a plain **byte sum** (`r4 += byte`) over sector reads, not a CRC | VERIFIED (listing) |

**Answer.** The ARM's flash layer is a log structured block table (wear levelling style): each 0x8000 word block carries a 4 byte header, blocks are classified and sorted by it, and the page table the SY receives is the sorted order. The identity table of s21 is the all-free case. The header values that make blocks live, their group and sequence fields, and the directory that maps a file to the (page, position) pairs are **not decoded**: the run search constants and the directory reader (callers of `0xC0050958`) were not read, so no mountable image exists yet. The 84 byte start offset of s20 (21 words) is still unexplained by this code (the SY page header is 0x20 words, the block header 2 halfwords).

**Next (concrete):** (1) read the constants of the run search at `0xC0051504` (`[obj + 0xC]`, shift `[obj + 0x24] + 8`, mask at `0xC00515AC`) from a live object dump; (2) take a stack at the first directory read after a live block (the three reads from `0xC004B634`) and decode the directory entry fields from its consumers; (3) only then build the image at run time from the `.nsmp4` and compare the flash fed run with the PCM feed run. The golden default flip, the decision entry and the pins are **not done**: the path is not verified.

**Update (same day, run-time experiments, test `the_uploaded_page_table_is_the_block_order_sorted_by_the_header_key`).** Writing headers into the modelled flash and reading the table the ARM uploads:

| Fact | Result | Tag |
|---|---|---|
| Page table law | entry `k` = (index of the `k`-th block in ascending key order) `* 0x4000`, key = `h0 << 16 or h1`, blocks of `0x8000` flash words. One live block 1 (`h0 = 4, h1 = 1`) gives `[0x4000, 0, 0x8000, ...]`; blocks 1, 2 with keys `4:2`, `4:1` give `[0x8000, 0x4000, 0, 0xC000, ...]`; live blocks in ascending key order along the flash leave the identity. Free blocks (`h0 = 0xFFFF`) sort after every live block in flash order | VERIFIED (4 runs, test) |
| Consequence for the SY | a logical SY page `k` is the `k`-th block by key, so a file image is laid out as blocks with ascending keys (`h0` not 0 and not `0xFFFF`, e.g. 4, and `h1 = k + 1`). With the page header of 0x20 SY words = the 0x80 byte block header `[o24 + 0] - [o24 + 4]` (`0x10000 - 0xFF80`), data 0x3FE0 words per page: the SY word is 32 bit and one page is one 0x10000 byte flash block | EMPIRICAL (object fields `0x901b6520`: block bytes `0x10000`, data bytes `0xFF80`); the 32 bit word ASSUMED |
| Objects | the boot builds four block table objects through `0xC00972C8`: two on the SMP chip (8080 and 112 blocks of `0x20000` bytes, header `0x100` bytes = the `0x80` word start of the SMP directory), one on the SY (8192 blocks), one on a 128 byte page device (the EEPROM, 0x1FFC units) | VERIFIED (object dump after boot) |
| Live block reads | each live block adds three word reads at its start (`0xC004B634`); nothing is read from block data (no `+0x40` read) and no directory read follows, with up to 40 live blocks | VERIFIED (probe) |
| Where the file directory sits | the library device the sample loader uses (`[device + 0x60]` directory with fields `+0x10` start, `+0x14` count, `+0x2C` vector of 0x40 byte entries: block count `u16` at `+0`, file id `u16` at `+4`) is filled by code that is **not run** against the modelled flash: `sample_bind.rs` hooks `0xC0094EA0` (file read) and `0xC0096264` (directory lookup) and writes that directory by hand. The sample device file is a 0x74 byte header (name, type word `0x6E736D70` at `0x68`) followed by the `.nsmp4` from byte `0x2C`: file word `w` is at flash word `w + 18`, the 21 word gap of s20 leaves 3 words (12 bytes) for an entry header (ASSUMED) | EMPIRICAL (`sample_bind.rs`, Python harness) |

**Where this leaves the mount.** The block layer is decoded enough to place data: build blocks with ascending keys, a 0x80 byte header, 0xFF80 data bytes each, files laid out one after another. What is missing is the layer above it that turns the logical stream into the library directory (`[device + 0x60]`): its mount code is not reached on any layout tried, so either it needs a header field I did not set (the group bits `h0 >> 2`, a type or version word in header bytes 4..0x80, or a file system superblock in the first data block) or it runs from a later UI task. Next: find the writer of `[directory + 0x14]` (the count) by a store watch while the sample library is opened, read the code around it, then fill that structure's source in the image.

## 24. The SMP pitch was the burst delivery of the ARM pairs (D205): paced after the boot log the voice plays note 60 (2026-12-05)

- **Checked:** 2026-12-05, `smp-key`, local v1.66 images, base `main` after PR 822. **Sources:** [smp-voice-pitch](smp-voice-pitch.md) s1 and s2 (D205), [smp-page-refill](smp-page-refill.md) s2, `crates/nord-sharc/src/runner/live_sy.rs` (`feed_fifo`, `unpaced`, D275), `golden/fw.rs`, s17 above. **Questions (peer):** (1) who delivers the start event to the four piano objects and does the firmware's own recall open the gate; (2) why the SMP data has no 261.6 Hz series.

**Answer to (2), the pitch.** s17 and s22 measured a flat 0.41 held signal with lines at 12 to 21 kHz and an autocorrelation of 0.08. That is the **runaway decode** of D205: the golden builds the SMP model `unpaced()` (D275, the boot log groups need one interrupt), so a key's ARM pairs (about 150) reach the ISR in one burst, the kill routine `0x1C0B3E..0x1C0B5C` wipes the start history that the ARM writes after the start request, and the order 3 predictor `3 y1 - 3 y2 + y3 + r` wraps at the 0.4 amplitude (a flat 0.41 peak). With the pace of the Python harness (`--fifo-pace 1`) the live history equals the reference decode ([smp-voice-pitch](smp-voice-pitch.md) s2). New opt-in `NS4_LLE_SMP_PACE=AT,N` (default off, no default flipped; `SyModel::with_pace_after`, `AudioBusNode::set_pace_after`): burst until the `AT`-th FIFO feed (the boot log), then `N` pairs per interrupt. Measured with the bus tap on, 2,500 ticks, note 60 at tick 312, frames 1,600 to 2,600 (sample rate 43,402 Hz, FFT 2^18 and autocorrelation lag 100..400):

| `AT,N` | smp hash | first frame | FFT peak | cents vs 261.626 Hz | autocorr lag, r |
|---|---|---|---|---|---|
| off (burst, the golden) | `2090e28e5c7ed8a2` | 574 | 19,489 Hz (broadband) | not a pitch | no peak (0.08) |
| 100,1 | `22b32f6d69309f66` | 1,950 | 271.2 Hz | +62 | 164, 0.46 |
| 200,1 (and 260,1: same hash) | `61da69857fea12c9` | 850 | **260.9 Hz** | **-4.6** | 165 (263.0 Hz), **0.77** |
| 150,2 | `5d4d97d3aff2ec71` | 675 | 259.3 Hz | -15.6 | 165, 0.82 |
| 150,4 | `504d26d31dd989f2` | 591 | 260.6 Hz | -6.8 | 165, 0.81 |

So the SMP voice plays **note 60 at 261 Hz** (the 2nd harmonic 529.8 Hz is next, the same series as the Python taps), VERIFIED by the run. A switch before the boot log ends (`AT` 100) loses part of it. Level and envelope are not a piano yet: the held peak rises slowly from 0.05 to 0.23 over the note instead of decaying, and the onset is 850 frames (the pairs queue at one per interrupt, about 150 interrupts of delay): both OPEN, not compared with the native render. `--matrix` with `NS4_LLE_SMP_PACE=200,1`: `arm=sb sharc=interp` equal, `AudioBus` and `ThreadedBus` replays equal, same digest. The engine path of `nord-lle` (`lle_system::wrap_node`, `pass_sched/isr.rs`) is `unpaced()` as well, so a live engine run with a piano has the same runaway; not changed here. The tap is still needed for the held level (the gate is s22), the pace is independent of it. **Not the page/position computation:** with the pace the stroke data produce the right pitch, so the descriptor law and the 0x20 word page header of [smp-page-refill](smp-page-refill.md) s2 hold in the golden too (a wrong page would not repeat at 165 frames); no SY style alignment offset is needed.

**Answer to (1), the start event.** What is shown:

| Fact | Result | Tag |
|---|---|---|
| Where `0xC00AAA58` (select) is called | only from three firmware sites: `0xC00BB4D4`, `0xC00BB610` (object update traversals, class vtable `0xC02B07A8`) and `0xC011FDF8` inside the edit store method `0xC011EC2C`. A call counter over boot, tick 0 to 1,600 and the note shows **no firmware call**; the only call is the harness bind (`lr` = the call sentinel) | VERIFIED (run, `CaptureCall`) |
| The edit queue at boot | `0xC011EC2C` runs 16 times at the boot (8 records for each piano store `0x91050FE0` and `0x910734B0`, called from the loop `0xC00B1D3C` that walks the dirty list `[parent + 0x8D0..0x8D4]`, stride `0x18`, bit mask `[parent + 0x8FC]`), for the edit ids `0xD8`, `0xE7`, `0xB4`, `0x15D`, `0x1A7`, `0x153` (kBank), `0x15C` (kEq) and `0x194`; **not** `0x152` kPosStatus, `0x154` kEntry, `0x155` kVariation. No select follows. So the EEPROM recall of this run marks no entry edit dirty | VERIFIED (run) |
| Edit dispatch of the entry ids | `0xC00CC4F0(store, 0, id, &value)` for `0x153`, `0x154`, `0x155`, `0x152` on both piano clients at tick 520 returns, posts the `0x9403E` / `0x94046` words of s22, and does **not** call the select | VERIFIED (run) |
| The type 12 event of s22 | the handler stub `0xC00A57D4` (the vtables `0xC0527150` and `0xC05271E0`; s22 hooked `0xC00A57D0`, two bytes off the entry) and its parser `0xC00A31FC` (bit reader at `[r1+4]`, `[r1+8]`) and `0xC00A5270` are **never entered** in 1,600 ticks, boot included. The events are decoded from a bitstream, so they are program or preset records, not key events | VERIFIED (run, hooks on the right entries) |
| The firmware's trigger of load and select | the UI path is documented: the PIANO SELECT dial (encoder 7) steps a piano list whose index vector `[view + 0x34]` is empty while no library is loaded, and the Program dial (encoder 6) recalls programs ([arm-oled-render](arm-oled-render.md) s15, s16, `tools/arm_events.py`). `Arm0::panel` is not implemented (`false`), so nothing in the Rust harness can turn them. The library list needs the FFS of s21 | EMPIRICAL (docs), not run here |

**Reading.** Recall and select are driven by the UI (dials and program list) and by the sound library list that the flash file system provides, not by a boot-time recall of the stored program: that is why the golden needs the bind stand-in. The boot's own dirty edits never reach the select, and the start event of the four objects (s22) has the same origin (a decoded record), so it is not available either. Nothing here opens the gate without the edit or the tap.

**Next:** (a) `Arm0::panel` for encoder 6 and 7 with the queue entry layout of `tools/arm_events.py` (tag `0xC053F9CC`, ring `0xC05613F4 + [0x8000C000] * 16`, 64 byte entries) and see whether a Program dial turn reaches `0xC011EC2C` with `0x154`; (b) the FFS image (the sy-flash-ffs session owns it, PR 821) so the piano list is not empty; (c) the level and envelope of the paced voice against the Python taps ([smp-voice-pitch](smp-voice-pitch.md) s3: 5.6 to 13.3 dB below native), and the pace in the engine path.

## 25. Panel injection: the Program and PIANO SELECT dials reach the firmware's scan decoder, and nothing else happens without a library list (2026-12-05)

- **Checked:** 2026-12-05, `smp-key` with the opt-in `NS4_LLE_PANEL`, local v1.66 images. **Sources:** `tools/arm_events.py` and `tools/arm_keys.py` (Gray sequence, ids, [arm-oled-render](arm-oled-render.md) s15 and s16), `crates/nord-lle/src/panel_seq.rs`, s24 above, s23 (block table). **Question (peer):** does a Program or PIANO SELECT dial turn make the firmware's own select run, and does the gate then hold without the tap or the edit?

New, opt-in (default off, no default flipped): `Arm0::panel` plays `PanelEvent::Encoder { index, delta }` as the Gray sequence of the key matrix (strobe `0x80`, four states per detent, each held 30 ticks, `panel_seq.rs`); `NS4_LLE_PANEL=TICK,ID,DELTA[;...]` adds such turns to the golden's input (ids 6 Program, 7 PIANO SELECT; the fingerprint names it).

| Fact | Result | Tag |
|---|---|---|
| The dial reaches the firmware | `NS4_LLE_PANEL=300,6,1` and `300,7,1`: the scan step decoder `0xC0082A9C` and the limiter `0xC007AEBC` run at ticks 302, 366 and 398 (three steps for one detent, as the Python note s15 says); without the injection they are not called in this window | VERIFIED (run, `CaptureCall`) |
| What it changes | **nothing observable**: the digest of `smp-key` at 2,500 ticks is `2090e28e5c7ed8a2` with and without the turn, `posts=2101` both, no call of `0xC00AAA58` (select), `0xC011EC2C` (edit store method) or `0xC00B38D8` (start) other than the harness bind at tick 200; the four gate zeros stay at 419 to 443 | VERIFIED (run) |
| Why | per the Python notes the Program dial with the modifier word cleared edits the selected menu item and PIANO SELECT steps a piano list whose index vector `[view + 0x34]` is empty while no library is loaded. No library list exists in the golden: the flash file system mount (`[device + 0x60]` directory, s23 of this note) is not reached | EMPIRICAL (docs) + VERIFIED (no effect) |

**Answer.** The UI route is open on the Rust side now and shows that a dial turn on its own does not start a piano: the firmware's select needs the library list that only a mounted file system provides, so the gate question stays tied to the FFS image (s23). Nothing here opens the gate without the tap or the edit.

**Engine path (report; changed by s26 and D283).** `lle_system::wrap_node` (used by the engine's `load_system`) and `pass_sched/isr.rs` build the SY and SMP models `.unpaced()` (D275), so a live engine run with a piano gets the same burst delivery and the runaway decode of s24; only the golden has the opt-in `NS4_LLE_SMP_PACE`. A default flip (burst until the boot log ends, then `DEFAULT_PACE`) needs the owner's OK.

**Next:** the file system mount (s23 next steps) so a library list exists, then a PIANO SELECT turn with the panel injection and a check of `0xC00AAA58` and the gate words.

## 26. The pace is the default of the live engine path (D283, 2026-12-05)

- **Checked:** 2026-12-05, local v1.66 images, `lle_golden --scenario smp-key|sy-key --ticks 2500 --matrix`, WAV analysis with an FFT and an autocorrelation of frames 1600 to 2600. **Sources:** s24 above, D275, D205, D283. **Question:** with the owner's OK, does burst-then-pace 1 as the default give the note without the env var?

| Run | hash | first frame | pitch |
|---|---|---|---|
| default (D283) | `61da69857fea12c9` | 850 | 260.9 Hz (-4.6 cents from 261.6), autocorrelation lag 165, r = 0.77 |
| `--legacy-unpaced` | `2090e28e5c7ed8a2` | 574 | runaway, r = 0.08 |

`sy-key`: default `1cbf4b5a5e3614b9`, legacy `5e3317cbcd5a9fc1`, same peak. The matrix is `equal` for the engine against the audio-bus and threaded replays in both modes (the replay nodes take the same switch). Gates, level and envelope are still open (s24, s25).

## 27. The `sy-key` gate tests read the SY through FX1 when the image directory has `FX/` (2026-12-22)

- **Checked:** 2026-12-22, OS v1.66 images, `arm/sample.nsmp4` = `Carina Accordion 1_PS 4.1`, `arm/eeprom-sample.bin` = "Acoustic Guitar" (`arm_screens.py boot`, `arm_store.py store`, `make_program_eeprom.py`), `SY/core1_sram.bin` from `ns4_dsp_raw.py` (s2's loader tool rejects that image). **Sources:** `tests/sample_layer_gate.rs`, `tests/sy_pitch_writer.rs`, temporary probe tests (not committed), [fx1-stage-gains](fx1-stage-gains.md) (D475), D343.
- **Question:** why do three of these tests fail on `main` with local images, while CI skips them?

**Cause.** `sy-key` names `sy`, `fx1`, `fx2`, but a chip loads only when its image is in the directory, and without both FX images `default_routes` sends the SY straight to the host. The tests read SY properties (pass-through hash, the oracle level, a 1e-4 threshold) from the host. With `FX/` present FX1 sits in between, so all three fail; without it all nine tests of the two files pass on the same commit.

**Not a model regression.** The pass-through assertion (`2c60d4646`) fails with `FX/` and passes without it at the commit that added it. The `0.5..0.7` level assertion is the only code change of PR 811, the commit a first-parent `git bisect` with `FX/` loaded names (the test passed before it because it had no level assertion). The DC test fails on the same assertion with `FX/` at the merge that added it (`32366b6ff`).

**What FX1 does to the SY lane** (`sy-key`, 9,000 ticks, `host[n + 4] = g x sy[n]`):

| Run | SY peak | Host peak | Peak ratio | Predicted `g` | Tag |
|---|---|---|---|---|---|
| no `FX/` | 0.623894 | 0.623894 | 1 | 1 | VERIFIED (hash equality at 2,500 ticks) |
| `FX/`, no `boot_log.jsonl` | 0.623894 | 0.082634 | 0.132449 | `0.1866 x (107/127)^2` = 0.132456 | VERIFIED |
| `FX/` and `boot_log.jsonl` | 0.623894 | 0.067140 | 0.107615 | the same `x 0.25 x 3.25` = 0.107621 | VERIFIED |

- 0.1866 is the master word (D39), 107 the program's synth layer A level (0.8425197 x 127), `0.25 x 3.25` the synth bus words that only the boot log carries (D475).
- `g` slews up after the note: 0.101 at the onset, 0.1187 700 frames later, 0.132434 6,000 frames later (no `boot_log.jsonl`, 100 frame least squares windows). A 2,500 tick run ends before it settles (peak ratio 0.12799). EMPIRICAL; which FX1 word smooths it is not traced.
- DC: without the pitch entry the SY output holds 0.00042086, so FX1 gives about 5.5e-5, under the test's 1e-4 "a sound" threshold. No DC removal was seen in these 2,500 ticks: the output was still rising with `g`.
- FX2's output is all zeros in this scenario; the host is FX1 alone.

**Change (tests only, no model, render or pin change).** SY level and DC are read at the SY chip's tap. The host is checked against SY: bit identical without FX; with FX, within 2e-5 of `g x sy[n - 4]` over the last 1,000 frames of the 9,000 tick run, and at 2,500 ticks a peak ratio in `0.9 g .. 1.001 g`. Negative control: a fader of 106 instead of 107 fails the long run with and without the boot log (max error 1.5e-3 and 1.2e-3).

## Implications

- A tier, bus or live change that moves one sample, one message or one core register shows up as a differing row, with the digest line of the chip that moved first.
- The exact reference itself is pinned only as far as the engine is driven: until a real chip produces sound, a pin proves determinism of state, not audio. The `silent` / `driven` label stops silence from reading as a pass.
- The replay equality covers the chips that are `Send` as built from `load.rs` slots (`CoreNode`, `SyNode`); the engine itself is single-thread, so the threaded bus is compared on the recorded stream, not run inside `LleEngine`.

## Follow-ups

- ~~Turn on `sy-key` and `smp-key`~~ done (see **SY and SMP scenarios**). Open, cause found in s7 (no sample bound, the ARM sends the SY nothing after the boot) and the first step fixed in s8 (a bound sample gives the SY 307 messages and a PREPARE state, still `silent`; s9: bind time and the release poll are not the cause, the ARM never reaches its GO store; s10: an SPI word stand-in and a PREPARE hold make `sy-key` `driven`, `smp-key` still silent): they stay silent (`silent` hash `7d2d3c8684678c25` at 2,500 ticks), and D275 (pace 1 by default, 2026-12-01) did not change that: the golden nodes replay the boot log and stay unpaced because its command groups need one interrupt, so the pace is not why the golden is silent ([sy-fifo-pace-census](sy-fifo-pace-census.md) s5, [sy-fifo-bias-census-rerun](sy-fifo-bias-census-rerun.md)); the `state` pin is what can disagree.
- PR 721 (lockstep, golden and crossed tier tests) and PR 722 (threaded bus FIFO fix) are merged; this change turns `tier_fixtures` into a public module and adds `golden`. PR 731 (`audio_compare`, merged) compares two renders by ear-level metrics (envelope, spectrum); this work compares bit digests. `lle_golden` can write the WAVs of a failing row for it; nothing is duplicated.
- Longer runs (`--ticks`) until a chip speaks, then re-pin and read the `driven` labels.
- In-block sample offsets: when the engine applies `handle_event_at` offsets, extend the live test with offsets that cross a tick boundary.
- A threaded bus inside `LleEngine` would let the engine rows run on it directly.
- ~~Engine-side core writes are not replayed~~ done for the SMP page refill (s17: `Replay::with_flash` runs the same watcher over the replayed posts). Any other engine-side core writer would need the same.
- `smp-key` (s17): find what moves the ARM piano layer objects to the state that writes `0.0` to `0x9403E`/`0x94042`/`0x94046`/`0x9404A` (about 18 ticks after the note, dispatcher `0xC00ABA1C`), then drop the bus tap stand-in; the held signal has no pitch of note 60 yet (autocorrelation 0.08), compare it with `tools/smp_voice_replay.py`.
- ARM-tier evidence without firmware: give the synthetic world an ARM program whose message words depend on superblock-executed arithmetic (the handler of `tier_cross_tests` is interpreted), then re-run the `add_reg` mutation; today only real firmware shows it.
- The uop tier together with `ThreadedBus` threads 1..N (the replays use interpreter nodes).
