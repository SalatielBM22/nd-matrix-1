# Unified LLE engine (`ns4-lle5`)

Status: implemented as an **offline, deterministic, slower-than-real-time** engine (Gate 1 found real-time exact LLE out of reach, [sharc-lle-realtime](../research/sharc-lle-realtime.md), D249). Code: `crates/nord-lle`; binary `lle_engine_run` in `crates/nord-tools`. Decision: D253. Measured run: [lle-engine-run](../research/lle-engine-run.md).

## Purpose

One Rust object, `LleEngine`, that boots ARM0 from the user's OS update, lets the firmware drive the five DSP images through the messages it emits, runs the DSP passes through the inter-chip audio bus and collects a host stereo buffer. Use: oracle, offline renders, null tests against the HLE engine, base for a hybrid. Not a playable instrument: no real time, OLED/LED and the panel key map are stubs.

## Modules

| Module | Role |
|---|---|
| `clock` | virtual time: ARM ticks to DSP passes |
| `arm` | `ArmHost` trait; `Arm0` (real, `nord-arm`) and `FakeArm` (scripted, tests) |
| `route` | ARM `Message` to `(comm, core)` node, L2 window forward, counters |
| `smp_refill` | `.npno` stroke table, descriptor detection, flash binding |
| `input` | `LleEvent` to ARM MIDI bytes / panel |
| `load` | directory layout, preset per image, default audio routes |
| `engine` | `LleEngine<A: ArmHost>`: composition, `step`, `render`, `digest`, `LleInput` / `LleTelemetry` |
| `tick_budget` | `TickBudget`, `tick_insns`, `LEGACY_TICK_INSNS`, `HARDWARE_TICK_INSNS`: the ARM instructions per tick, derived from the firmware clocks |
| `digest_parts` | `LleEngine::digest_parts` (host, ARM, counters, per core), `delivery_digest`, `content_digest`, `delivery_passes` of the message log; `digest()` itself is unchanged. The log (`record_messages`; `lle_engine_run --delivery` or `--dump-msgs`) holds at most `DEFAULT_MSG_LOG_CAP` entries (2^20, 24 MiB); later messages are counted in `msg_log_dropped` and the tool prints `TRUNCATED` |
| `tiers`, `arm_tier`, `node`, `tier_chips`, `engine_tiers`, `telemetry` | the fast execution tiers behind `EngineTiers` and their timing (section Tiers) |
| `golden` | the golden render harness: per-chip digests, pin file, tier and bus equivalence matrix (section Golden render) |

Reused unchanged: `AudioBus` / `BusNode` / `CoreNode` / `SyNode` / presets (`crates/nord-sharc/src/runner/`), `Machine` (`crates/nord-arm`), `lle_io` rings and traits (`crates/nord-core`). Added to `nord-sharc`: `BusNode::post` (queue one ARM message for the node's next pass), `AudioBus::{post, every, node_ns, node_levels}` (per-node wall time and input/output `Level` = peak, RMS, first non-zero tick).

## Who owns time

The **ARM timer tick** (24 kHz, 41.67 us, D130) is the master clock. One `LleEngine::step` is one tick, in this fixed order:

1. `ArmHost::tick`: ARM0 runs `Arm0::tick_insns` instructions with idle skipping, then the timer interrupt. The budget is a `TickBudget` ([`tick_budget.rs`](../../crates/nord-lle/src/tick_budget.rs), D268, `lle_engine_run --tick-budget`; `--delivery` prints the delivery digests): `Legacy` 200,000 per tick (default, ASSUMED: 4.8 G instructions per second, 10.5 x the ceiling), `Hardware` 19,000 (456 MHz / 24 kHz at CPI 1, the ceiling; the clock is a firmware constant, OQ47). Idle and key handling need a median 4.7 k per tick, so the budget is a cap there and changes nothing; the program load is one 6.5 M instruction stretch that the budget cuts into 33 (legacy) or 384 (ceiling) ticks, which moves the last decile of its messages to a later pass (2.4 x at the ceiling) and changes the digest of five of seven cores ([arm-tick-budget](../research/arm-tick-budget.md) s4).
2. Messages completed in that tick are drained, each routed and `post`ed to its node.
3. `clock.tick()` returns the DSP passes owed: `floor(t * 1,388,875 / 1,536,000)` cumulative (0.9042 per tick, integer, `tools/arm_dsp_link.py`). Each is one `AudioBus::run_tick` (one pass period = 2 frames at `FRAME_RATE` 43,402.34375 Hz; FX cores every 2nd tick).

Messages posted in step 2 are delivered before the node's next pass (`before_pass`). A node that runs every pass sees a message within that tick's pass; an FX node (`every = 2`) can wait for its next pass, up to two ticks. A message's pass number is the node's own pass counter, not a wall clock.

The host buffer is at the **DSP frame rate**, not 48 kHz; resampling is not implemented.

## Message routing

`route::classify` (port of `tools/arm_dsp_route.py::Router`). Comm index FX 0, PNO 1, ORG 2, SY 3, SMP 4 (ASSUMED, `arm-param-messages.md` s3).

| Message | Destination |
|---|---|
| path 2, comm 0..2, `0x28000000 + 4w` | core 1, DM word `w` |
| path 2, comm 0..2, `0x28800000 + 4w` | core 2, DM word `w` |
| path 2, `0x20000000..0x28000000` (L2 window) | core 2 of the same chip, DM word `byte >> 2` |
| path 2, word `>= 2^20` | counted `skipped` |
| path 1, comm 3 or 4 | SY / SMP node (FIFO address, `SyModel::send`) |
| anything else, or no node owns it | counted (`router.counted`) |
| a bad SMP descriptor (`rec11` outside the directory) | counted `stats.bad_descriptors`, skipped, no fault |

Nodes are registered by `(comm, core)`; a missing image just leaves its messages counted. Driven in the run: PNO core 1 and 2, **ORG core 1** (own preset `org1`, mailbox `DM(0xB00E1)`, poll loop `0x125DF3`, Core1 gates), ORG core 2, SY, SMP, FX 1, FX 2 (eight nodes, `SLOTS`). **SY is addressed only by the ARM boot** (290 path 1 words): the boot's DSP traffic goes to the real EMIFA ports, which `Arm0` does not capture, so the engine takes it from a recorded log (`load::parse_boot_log`, `BootLogArm`, `docs/research/lle4-live-audio.md`); after the boot no program or key makes the ARM address SY. With the boot stream every message has a chip (`counted` 0). Claiming "all DSP cores produce audio" is wrong: only PNO core 1 (organ) and FX 1 do, see the research note.

## DSP to ARM return path (`ns4-nds8`)

The three SPI read routines are answered inside `Machine` (`install_dsp_return`, installed by `Arm0`): layer 1 the SY idle voice mask, layer 2 the shadow of every word the ARM itself sent (`DspReturn::observe`, fed by `drain_messages_into`), else 0. **Not ported** (noted in `docs/research/arm0-rust-runtime.md`): the live-chip layer (read the word from the running DSP core) and the initial-image layer. Both need a synchronous call from inside an ARM hook into a DSP node; the engine runs the ARM first and the DSP afterwards, so a live read would see the state of the previous tick. Open.

## SMP page refill (`ns4-pnoc`)

`bind_smp(npno)` (file capped at 512 MB like `live_flash::load`) gives the SMP core the file as flash (`epchain` model, external-port DMA) and starts a `SmpRefill` watcher on every SMP message. A descriptor is `rec[-11]`, `rec[-10]`, `rec[-9]` in consecutive DM words with `rec[-9]` a stroke frame count; if `rec[-10]` obeys the page law (`smp-page-refill.md` s2) and `rec[-11]` is new, `live_flash::place` positions the file and writes the directory. A `rec11` that would overflow or leave the directory is counted as a bad descriptor and skipped (`live_flash::place` returns `Err`, no panic); `parse_strokes` uses checked arithmetic on firmware-controlled offsets. Without a bound file the SMP chip gets its messages but its page reads find no flash.

## Input and telemetry

`LleInput::handle_event`: note, CC, pedal, pitch bend, aftertouch, program change become raw MIDI bytes on ARM UART2 (`ArmHost::midi`). Panel events go to `ArmHost::panel`, which `Arm0` does not model (control id to key-matrix table not ported): counted as `events_unmodelled`. `LleTelemetry::fill_telemetry` fills the frame counter and ARM milliseconds only; OLED and LEDs stay zero (stub, `ns4-lle6`).

## Tiers (`ns4-lle8`)

`EngineTiers { arm: ArmTier, sharc: SharcTier }`, default `Baseline` / `Interp` = the behaviour before the tiers existed. **Every combination must give the same `digest()` and host buffer**; that is the contract, and the tests below are its evidence.

| Side | Tier | Runs | Needs |
|---|---|---|---|
| ARM0 | `Baseline` | `Machine::run_tick_idle` | |
| ARM0 | `Superblock` | the `run_idle_skip` schedule with `sb::run::run_sb_full` as slice runner (`arm_tier`), then low-memory zeroing and the timer interrupt | |
| ARM0 | `Native` | `Superblock` plus `NativeBackend` when `native::available()` | cargo feature `nord-lle/sb-native` |
| SHARC | `Interp` | `lean_pass` | |
| SHARC | `Uop` | `Core::enable_uop` (via `arm_for`, idle pc as stop pc) and `lean_pass_uop` (tier 1) | |
| SHARC | `Native` | `Uop` with `UopConfig::native` (tier 2; the sources are stubs and degrade to tier 1) | cargo feature `nord-lle/uop-native` |

A native tier without its feature is refused (`EngineTiers::check`, `LleEngine::set_tiers`), never run as something else. With the feature but no native code on the host, the ARM tier reports `native_active = false` and runs tier 2 (exact, `arm0-superblocks.md` s1).

**API.** `LleEngine::new_tiered(arm, TieredChips, routes, precision, tiers)`, or `new` + `attach_handles` + `set_tiers`; `set_tiers` between ticks switches ARM0 at once and each SHARC node at its next pass (a boundary the clock fixes). `tier_chips::build_tiered_chips(images, tier)` is `load::build_chips` with `TierNode` wrappers: a `Box<dyn BusNode>` hides the pass engine and the audio bus files are not this crate's, so the wrapper owns the `CoreNode` and implements `BusNode` by delegation. `lle_engine_run` builds them only when a SHARC tier or `--telemetry` is asked for.

**ARM0 and the seam.** `Machine::run` does not call the tiers yet (W4-SEAM), so `Arm0` owns the `SbState` and `arm_tier::tick` repeats `run_idle_skip` line for line with one change (the slice runner). The probes and `inject_irq` run on the interpreter and pop `Mem::stale_code` without telling the state, so the cache is flushed after each (`SbState::flush_all`): exact, and costs rebuilding hot traces; the seam's placeholder protocol replaces it. `set_tier` starts from an empty cache (baseline ticks pop stale pages unseen). The tier hotness is `SbConfig::default().hot` (24), ASSUMED, speed only.

**SHARC nodes.** `TierNode::sync` runs at the start of a node's pass: `disable_uop`, then `arm_for` for `Uop` / `Native`; the counters of a disarmed period are banked, so the report sums them. SY and SMP (`SyNode`, `SyModel::pass`) have no uop pass loop: they stay on the interpreter and report `effective = Interp` whatever was asked.

**Telemetry.** `LleTelemetry::fill_telemetry` fills `TelemetrySnapshot`, the fixed-size panel payload of `nord-core` (not this crate's), so the tier data is in `LleTierTelemetry::tier_report() -> TierReport`: ARM time per engine step, per node pass time (message delivery, input, pass, output), p50 / p99 / max in ns, the ARM tier counters (traces built and entered, guest instructions in traces / tier 1 / generic, flushes, idle skips; summed over all tier periods, `set_tier` banks the ending one) and per node the uop split `steps_uop`, `steps_interp_uop`, `steps_core_step`, `steps_native`, `translations`, `smc`, `maintain_calls` plus `native_active` (native blocks really ran: false on a `Native` node means it ran tier 1). Times go into a fixed log histogram (`Series`: 16 buckets per power of two, relaxed atomics): no lock and no allocation on the pass path, p50 and p99 are bucket upper bounds at most 6.25 % above the sample, max and total are exact. `reset_timing()` drops the samples after a warm-up. Wall times are never part of the digest. `lle_engine_run --telemetry FILE` writes it as JSON (schema 2, `lle_engine_run/tiers.rs`; schema 1 had `truncated` and no `native_active` and had no reader). `--no-arm` has no ARM0 to tier: the ARM option is not applied and the run prints that; `--check-baseline` states what it compared (ARM tier on or none, DSP nodes on the uop engine) and says so when nothing ran on a fast tier.

**Boot is not tiered.** `Arm0::boot` runs the init array and the boot to the main loop on the baseline; only the ticks after it use the ARM tier. `--check-baseline` and every test below therefore compare the run after the boot, not the boot.

**Evidence** (`tier_tests.rs`, `tier_arm_tests.rs`, `tier_cross_tests.rs`, synthetic images only):

| Test | Shows |
|---|---|
| `the_baseline_is_not_trivial_...` | digests move at every checkpoint and the host buffer is not silence, so equality means something |
| `every_tier_combination_equals_the_baseline_...` | digest at every checkpoint and the host buffer bit equal for all combinations; the uop engine ran (`uop_step_share > 0.5`) |
| `switching_tiers_mid_run_in_every_order_...` | forward and reverse tier walks, a return to the baseline, a jump |
| `code_written_into_a_dsp_code_page_...` | a changed, an identical and a restored code write between ticks (`translations`, `maintain_calls` seen); the patch changes the run |
| `an_arm_write_into_its_own_code_page_...`, `switching_the_arm_tier_around_...` | ARM `str` into the page its loops run from, with a timer handler each tick, `hot` 0 and 3, switches around the write |
| `a_key_through_arm_dsp_and_the_fx_chain_gives_a_deterministic_non_silent_host_buffer` (`tests/live_audio.rs`) | real images, boot stream, volume event and a key: PNO core 1 and FX Core1 sound only after the key, host peak above 1e-3, two runs give equal digest and bit-identical buffers, a no-key control run is silent; skips with a message unless `NS4_LLE_DIR` is complete ([lle4-live-audio](../research/lle4-live-audio.md)) |
| `the_program_exercises_flags_and_mr` | the fixture is not blind: MR is written, AZ takes both values, `IF EQ JUMP` goes both ways |
| `every_tier_combination_stays_in_lockstep_...`, `a_switching_walk_and_dsp_code_writes_...` | a baseline and a tiered engine side by side, every DSP core compared with `Core::state_mismatch` after every tick: flags, MR, STKY, USTAT, float extensions and the interrupt latches, which `digest()` does not hash |
| `the_digest_does_not_hash_flags_but_...` | a flipped AZ and a changed MR leave the digest equal and are found by `state_mismatch` |
| `the_default_path_is_byte_identical_...` | plain `CoreNode`s (no wrapper) reproduce `GOLDEN`, four pinned checkpoint digests of the FakeArm DSP world (EMPIRICAL, a regression pin), and equal the `TierNode` path |
| `real_arm_messages_into_tiered_dsp_nodes_...`, `switching_both_sides_...` | a real `Arm0` whose timer handler sends one DSP message per tick through the ORG port, into tiered nodes: both matrices crossed, switches on both sides, ARM traces entered |
| `the_real_boot_is_identical_across_tiers_...` | the first ticks of the real boot, every combination; skips with a message unless `NS4_LLE_DIR` names the images of `load/mod.rs` (`NS4_LLE_TICKS`, default 400) |

Mutation checks, run by hand: flipping a register after arming made the three DSP comparison tests fail; adding 1 to MRB after arming (state the digest does not hash) passed every digest test and failed the two lockstep tests; dropping `inject_irq` from the tier tick made the two ARM tests fail.

**Not shown.** No real firmware ran in the session that wrote this: the real-boot test skipped. No speed figure here is a measurement; the telemetry exists so the gates can take them. Open (TECH_DEBT TD-26): fold `tier_chips` into `load/mod.rs`, give the SY and SMP body a `Send` bound; SY and SMP nodes on the uop engine.

## Golden render and equivalence (`ns4-lle10`)

Contract: the exact render (ARM0 + SHARC emulation, baseline tiers, single-thread `AudioBus`) is the reference; the speed tiers, the threaded bus and the live bridge must never change a sample. `crates/nord-lle/src/golden/` checks it; the method, the commands and when a pin may change are in [golden-audio](../research/golden-audio.md).

| Piece | Role |
|---|---|
| `Tap` / `Replay` | `BusNode` wrappers: digest a node's output (FNV-1a over sample bits, finite count, peak, first non-zero frame) and record the ARM messages it accepted; `Replay` posts a recorded stream before the pass that saw it, so any bus runs the same input |
| `scenario` | `idle`, `pno-key`, `org-key`, `fx-chain`, `sy-key`, `smp-key` run; `smp-key` boots `DIR/arm/eeprom-piano.bin` (Astoria Grand), binds `DIR/arm/piano.npno` on piano layer A at ARM tick 200 (`PianoBindAtArm`, ASSUMED tick), serves it as the SMP flash (`LleEngine::bind_smp`; `Replay::with_flash` repeats the page refill on the buses): `smp posts=2101` and `driven`; the post stage ring gate closes after about 600 frames while the voice goes on, so the SMP is read from the bus pair `DM(0x9404E)` (`SMP_BUS_TAP`, ASSUMED stand-in, `BusNode::set_bus_tap`): peak 0.41 held, 1.2 on the release, [golden-audio](../research/golden-audio.md) s17); the next sentences describe the SY side; the last two boot with `DIR/arm/eeprom-sample.bin` if present, and their `sharc=uop` matrix rows are `SKIPPED` (SY and SMP have no uop path). The SY and SMP models default to `pace 1` (D275, one ARM pair per audio interrupt); the nodes that replay the recorded boot log (`golden/fw.rs`, `wrap_node`, `IsrDrive`) call `SyModel::unpaced()` because its command groups need one interrupt. Both scenarios are silent (`peak 0`) with that setting, and the cause is upstream of the pace: without a bound sample the flagged synth layer is empty and the ARM sends the SY nothing after the boot (`sy posts=290 after-pass-2=0`). With `DIR/arm/sample.nsmp4` `sy-key` binds it (`sample_bind::bind_samples`, after the boot, fingerprint includes the bytes): `sy posts=307 after-pass-2=17`, voice 0 reaches PREPARE, still silent; `DspReturn` answers the SY release mask `DM(0x9219A)` from the PREPARE messages it saw (`sy_release`, ASSUMED); two more stand-ins installed by `BindAtArm` (ASSUMED, [golden-audio](../research/golden-audio.md) s10): the tick word counts inside the timer interrupt (`Machine::irq_tick_step`, so the voice update's wait loops end on their deadlines and the ARM sends the 23 SY messages of the Python run, ending in GO `0x1C084C`), and the messages sent inside that interrupt reach the SY at the engine tick that matches the time the ARM waited there (`BindAtArm::with_irq_delay`: `Message::age` = tick word counts since the interrupt began, `irq_delay::DelayLine`, `AGE_PER_TICK` 12, order kept), so the SY runs its passes between PREPARE and GO as it does on the Python path: `sy-key` is then `driven` (2,500 ticks, `--matrix` equal; a DC level until `BindAtArm::with_pitch_entry` writes the modelled pitch entry `e`, then a 2,192 Hz 16 sample loop at the native rate; with `sample_pcm::ring_pcm` feeding the decoded sample into the voice ring (`PcmFeed`, `BusNode::set_pcm_feeds`, ASSUMED, D150) the spectrum has 261.6 Hz and its octave plus the sample's own 5th harmonic at 1.3 kHz; golden-audio s11 to s13), the DSPs do not run while the interrupt waits ( `lle_golden` prints a `posts=` line per chip; [golden-audio](../research/golden-audio.md) s7). Every firmware run also sends the volume event (`FirmwareWorld::arm_messages`, level 127 ASSUMED), and `pno-key` and `fx-chain` boot with `DIR/arm/eeprom-organ.bin` (B3 Old Forest) when present: with both, `pno1`, `fx1` and `host` are driven (`pno-key` 2,500+ ticks); without the volume event FX is zero, with the piano EEPROM every chip is zero ([golden-audio](../research/golden-audio.md) s6) |
| `pin` | `.reference/golden/lle-golden.txt` (git-ignored, `NS4_LLE_GOLDEN` overrides): per scenario `images` (FNV of the loaded bytes), `state` (`LleEngine::digest()`), one digest per chip and `host`; non-default `--velocity V` keys are `name@ticks:vV` (`pin::key_with_velocity`) so velocities coexist without colliding |
| `matrix` | engine on every ARM tier x SHARC tier, the message stream replayed on `AudioBus` and on `ThreadedBus` with 1..=N threads; every combination of `EngineTiers::all()` is listed, a row the build cannot run as `SKIPPED (reason)`, never dropped; a SHARC tier that ran no uop step, or an ARM tier whose host reports 0 superblock entries, fails (equality would be vacuous); a host ARM without tiers (`EchoArm`, `sb_enters` is `None`) cannot be checked and the row note says so |
| `synth`, `fw` | `World`s: synthetic chips behind a scripted ARM (everywhere), and the firmware images of `load.rs` (`NS4_LLE_DIR`; set but unusable fails, unset is a visible skip, `NS4_LLE_GOLDEN_REQUIRE=1` makes every skip a failure); `NS4_LLE_SMP_NO_BUS_TAP=1` (opt-in, default off, `fw/env.rs`) disables `SMP_BUS_TAP` so the SMP chip reads its post-stage ring buffer instead (enters the fingerprint as `smp no bus tap`, used for OQ20 M3) |
| `cli`, `lle_golden` | `--write`, `--check`, `--matrix`, `--synthetic` (`--synthetic --write` needs `--pins FILE`, never the default pin file); `--velocity V` (1..=127, default 100) overrides the note-on velocity, enters the fingerprint and pin key (`:vV`) only when `V != 100`, and should be paired with `--pins FILE` for experiments; `--sharc-tier interp\|uop\|uop-native\|uop-checked` picks the SHARC tier of a `--check` or `--write` run (`uop-checked` replays every pass on the interpreter and panics on a difference: an exactness run, not a speed tier, not in the matrix) and `--times` prints the pass times per node |

**Evidence** (`golden/harness_tests.rs`, `matrix.rs`, `run.rs`, `fw_tests.rs`, `crates/nord-plugin/tests/lle_offline_live.rs`):

| Test | Shows |
|---|---|
| `an_empty_pool_gets_five_row_slots_and_a_filled_one_is_left_alone`, `the_second_container_of_a_pump_gets_the_rows_of_core_2`, `the_pumps_of_the_pno_list_get_the_rows_of_the_pno_chain`, `the_install_host_wraps_arm0_and_the_sample_bind_host` (the install also wraps the piano and sample scenarios), `unit_types_go_to_the_pending_word_of_the_units_the_closure_selects` (with `NS4_LLE_FX_AMP=C1,C2` the amp units get a type and the commit runs; no change of the host output measured, rounds 21 and 22), `an_object_that_is_not_a_pump_is_not_touched` (`fx_install_at.rs`) | the opt-in `FxInstallAt` host (`NS4_LLE_FX_INSTALL=AT,EVERY`, default off, D22 / D136) gives each empty write-slot pool of the FX stage pumps five free slots (kind = stage row, core 1 `0x23..`, core 2 `0x00..`) and runs the pump install pass, so the firmware writes its own stage records; a non-pump object is left alone. With it FX core 1 runs the firmware-installed stages without a fault, and the pumps of list `0x9116E3B0` post the PNO core 1 chain (kinds `0x46..`); host peak -30.9 dBFS vs the native core -8.5 (-22.4 dB, envelope corr 0.975), but FX1 is still a flat gain under the lane, no amp / Mod / reverb audible, [lle-fx-stage-install](../research/lle-fx-stage-install.md) rounds 14 to 20, so it is a diagnostic, not a working FX chain |
| `ranges_parse_and_bad_items_are_errors`, `a_line_lists_hex_words`, `a_trace_collects_one_line_per_push_and_writes_them`, `pokes_parse_and_bad_items_are_errors` (`golden/dm_dump.rs`), `dup_offsets_parse_hex_items_and_skip_bad_ones` (`runner/audio_bus_node.rs`), `copies_parse_and_bad_items_are_errors` (`golden/dm_dump.rs`) | the opt-in `NS4_LLE_DM_DUMP=name:BASE:LEN,...` prints data memory words of a chip to stderr after the last tick of a golden run, and `NS4_LLE_DM_TRACE=name:BASE:LEN,...` with `NS4_LLE_DM_TRACE_FILE=PATH` writes them after every tick (both read only, default off), and `NS4_LLE_DM_POKE=name:ADDR:VALUE:TICK,...` writes one word before a tick (experiment aid, default off; `NS4_LLE_FX_DUP=0x28,0x50` copies the FX1 input frames to the other two input blocks, also default off, round 39; `NS4_LLE_DM_COPY=from:ADDR:to:ADDR:LEN,...` copies words between chips after every tick, default off, round 43; round 35 used it to show the Vox host is silent only because five unit gain pairs stay at -0.05); round 26 of [lle-fx-stage-install](../research/lle-fx-stage-install.md) used it to show the serial transmit blocks `DM 0xB0000` / `0xC0000` of the tone chips are zero in the LLE |
| `writes_in_the_window_are_logged_in_order_and_others_are_not` (`core/window.rs`), `links_parse_with_default_and_explicit_base_and_bad_ones_fail`, `a_window_write_reaches_the_other_chip_only_when_the_link_is_set` (`core_alias.rs`) | the opt-in `NS4_LLE_CORE_ALIAS=from:to[:BASE],...` (D287, [lle-core-alias](../research/lle-core-alias.md)): writes of chip `from` into the other-core window `0x0A200000..0x0A2FFFFF` (the other core's `DM(w)` at word address `0x0A200000 + w`, VERIFIED for PNO core 1 to core 2) are written into `DM(addr - base)` of chip `to` after every ARM tick; one direction per link, reads not mirrored, timing per tick (ASSUMED); default off, digests unchanged. `NS4_LLE_CORE_ALIAS_OPTS=reads,pass` (D373, tests `a_window_read_sees_the_other_chip_only_with_the_reads_option`, `per_pass_delivery_happens_at_the_writers_pass_not_at_the_end_of_the_tick`, `opts_parse_and_reject_unknown_words`, `reads_are_logged_only_when_asked_and_a_mirrored_word_is_not_a_write`): `reads` refreshes the window words `from` has read from `to`'s `DM` (before `from`'s pass and after `to`'s; the first read of an address is stale), `pass` delivers writes after the writer's pass through `AudioBus::set_pass_hook` instead of after the tick | FX core 2 writes its output into FX core 1 through base `0x0A000000` (`fx2:fx1:0A000000`, [lle-amp-stage](../research/lle-amp-stage.md) addendum 8); it is opt-in like every link and changes no default route.
| `transmits_parse_and_bad_ones_fail`, `a_block_lands_at_its_receive_block_only_when_set` (`strip_tx.rs`) | the opt-in `NS4_LLE_STRIP_TX=from:ADDR:to:BLOCK,...` ([lle-strip-tx](../research/lle-strip-tx.md)): after every ARM tick the 80 words at `DM(ADDR)` of chip `from` are copied to receive block `BLOCK` (0 to 2) of chip `to`, at `DM(0xC02C5)` (default `0xC01BC`) + 0x28 x block; geometry VERIFIED (L2 descriptors), source-to-block mapping ASSUMED beyond PNO core 1 to block 2, per-tick timing ASSUMED; default off |
| `tone_chips_get_the_epdma_model_and_smp_the_chain` (`load/mod.rs`), `ctl1_rising_dmaen_executes_chained_tcbs_and_saves_back_indices` (`fir_accel.rs`) | the opt-in `NS4_LLE_FIR_ACCEL=1` (`load::FIR_ACCEL_ENV`, default off): attaches `core::periph::FirAccel` to `pno1` (`FIR0` MMRs `0x310C_3000..=0x310C_3070`) so PNO core 1's 4-channel 370-tap Leslie cabinet FIR TCB chain runs with index save-back when `NS4_LLE_FX_INSTALL` installs `0x1256AD`, eliminating the 8-pass sawtooth ([b3-leslie-fir-accel](../research/b3-leslie-fir-accel.md)) |
| `a_word_is_read_by_offset_and_core_bit`, `the_hooked_call_stores_the_word_and_steps_over_the_bl`, `serving_counts_drops_the_zero_r5_hook` (`pool_dm.rs`), `a_v166_layout_with_a_bl_at_the_site_gets_the_hook`, `v166_reverb_line_length_sites_get_pool_read_hooks`, `reverb_line_length_read_serves_boot_words_for_0x34_and_0x38`, `reverb_site_without_a_bl_is_not_hooked` (`boot_pools.rs`) | the opt-in `NS4_LLE_BOOT_POOLS=1` (default off, D312, D349): the ARM's FX pump constructor reads each stage pool's size from the DSP boot images (`Hook::PoolRead` at `0xC0228394`) and allocates the free slots itself, so the firmware pump installs the PNO core 1 chain (`0x1256AD`) without `NS4_LLE_FX_INSTALL`; placement of the 18 rows among the four heads follows the DSP counts (31 words differ from the `FxInstallAt` one, same rows), [lle-boot-slot-counts](../research/lle-boot-slot-counts.md). It also serves `PoolDm` at the two path-2 reverb delay-line length read sites of the FX unit constructor (`0xC011738C`, `0xC0117770`, v1.66) so the 12 reverb records receive `0xC44` / `0x5000 << 1 = 0xA000`, replacing the saturated `DM 0x94384` block with an audible decaying tail (`+57.4 dB` / `+82.5 dB`) and completing the 40,000-tick run past tick 22,400, [lle-program-reverb](../research/lle-program-reverb.md) s6; multi-type tail/width verification (`BoothPredelay`, `Hall`, `Cathedral`) and comparison against the native FDN are recorded in [lle-reverb-compare](../research/lle-reverb-compare.md) |
| `the_edit_text_parses_hex_ids_and_decimal_values`, `a_bad_item_is_named`, `a_unit_is_found_by_its_vtable_and_its_cell_by_the_table_walk`, `an_id_the_unit_does_not_own_has_no_cell_and_no_dispatch` (`fx_unit_edit.rs`) | the opt-in `NS4_LLE_FX_EDIT` (D313): firmware edit ids dispatched to the FX units so the pump installs the program reverb stages ([lle-program-reverb](../research/lle-program-reverb.md)) |
| `windows_parse_and_bad_ones_are_named`, `the_report_lists_the_module_pointers_of_a_unit_with_their_two_length_words` (`arm_wwatch.rs`) | the opt-in `NS4_LLE_ARM_WWATCH` / `NS4_LLE_ARM_CALLS` store census and call capture at the first `FxInstallAt` tick (D323, measurement only) |
| `requests_parse_and_bad_ones_are_errors`, `apply_sets_the_core_trace_and_write_needs_a_file` (`golden/pc_trace.rs`) | the opt-in `NS4_LLE_PC_TRACE=name:LOPC:HIPC:LIMIT[:DMBASE:DMCOUNT]` with `NS4_LLE_PC_TRACE_FILE=PATH` ([lle-amp-stage](../research/lle-amp-stage.md)): the core's step trace for one chip, registers and data words at every pc in the range; interpreter tier only; default off |
| `items_parse_and_bad_ones_are_errors`, `merge_keeps_tick_order_and_existing_events_first` (`golden/cc_inject.rs`) | the opt-in `NS4_LLE_CC=CC:VALUE:TICK,...` adds channel 0 control changes to a golden run through the ARM MIDI path (default off, no pinned scenario sets it); CC 4 is the swell pedal word (`lle-amp-stage` addendum 12) |
| `items_parse_and_bad_ones_are_errors`, `replace_swaps_the_note_script_and_keeps_other_events`, `the_default_script_is_velocity_100_on_at_an_eighth_off_at_five_eighths`, `keys_win_over_the_velocity_flag_and_say_so` (`golden/keys_inject.rs`), `a_key_script_changes_the_run_and_the_default_script_does_not` (`golden/harness_tests.rs`), `write_is_refused_while_a_key_script_is_set_and_check_is_not` (`golden/cli/tests.rs`), `a_set_key_script_changes_the_run_and_cannot_be_pinned` (`tests/keys_env.rs`: reads the real variable through `cli::run` in its own process) | the opt-in `NS4_LLE_KEYS=NOTE:VEL:ON_TICK:OFF_TICK[:REL][,...]` (at most 64 keys) replaces the scenario's notes with key presses sent to the ARM as MIDI bytes on UART2 (default off, no pinned scenario sets it; `--write` refuses it; with `--velocity` the keys win and a warning is printed); [lle-keybed-uart2](../research/lle-keybed-uart2.md), D370 |
| `counters_print_one_line_each_with_chip_names`, `the_report_exists_only_when_the_switch_is_on`, `only_unset_empty_and_zero_leave_the_print_off` (`golden/router_stats.rs`) | the opt-in `NS4_LLE_ROUTER_STATS=1` prints after the run how many ARM messages the router saw per router classification bucket `(chip, core, path)` (an L2 window store is bucketed as core 1 and forwarded to core 2 when the chip has one, counted under `l2_forwarded`, not `delivered`; without a core 2 node it is counted under `l2_dropped`) and delivered per `(chip, core)`, plus the skipped, counted and L2 counters; read-only, default off; counts only (EMPIRICAL) |
| `requests_parse_and_bad_ones_are_errors`, `hits_are_grouped_by_pc_most_frequent_first`, `apply_arms_the_core_watch` (`golden/rwatch.rs`) | the opt-in `NS4_LLE_DM_RWATCH=name:ADDR:LEN:LIMIT` with `NS4_LLE_DM_RWATCH_FILE=PATH` ([lle-amp-stage](../research/lle-amp-stage.md)): the core's load watch for one chip, written as one line per reading pc; interpreter tier only; default off |
| `the_smp_pace_value_is_at_comma_n_and_anything_else_is_off` (`fw_tests.rs`), `a_pace_after_switches_a_burst_model_to_paced_delivery_at_the_given_feed` (`live_sy.rs`), `a_node_takes_a_pace_after_it_was_built` (`audio_bus_sy.rs`) | the opt-in `NS4_LLE_SMP_PACE=AT,N` (default off) keeps the burst delivery of the boot log until the `AT`-th FIFO feed of a piano scenario's SMP, then paces `N` pairs per interrupt; with `200,1` note 60 sounds at 260.9 Hz ([golden-audio](../research/golden-audio.md) s24) |
| `the_live_model_bursts_the_boot_then_paces_and_the_legacy_choice_never_paces` (`live_sy.rs`), `a_replay_node_bursts_for_good_and_a_live_node_paces_after_the_boot` (`lle_system.rs`) | D283: the live engine SY and SMP nodes burst the boot log (200 feeds), then pace 1 by default; replay nodes with recorded messages stay burst; `--legacy-unpaced` / `NS4_LLE_LEGACY_UNPACED` restores the burst; measured `smp-key` 260.9 Hz against the runaway, [golden-audio](../research/golden-audio.md) s26 |
| `the_sequence_presses_one_state_per_dwell_and_ends_idle`, `forward_and_backward_turns_hold_the_gray_levels_in_opposite_order`, `a_detent_is_four_states_and_the_ids_map_to_pairs` (`panel_seq.rs`), `panel_turns_parse_as_tick_id_delta_and_malformed_entries_are_skipped` (`fw_tests.rs`) | `Arm0::panel` plays encoder turns as the Gray sequence of the key matrix (ids 6 Program, 7 PIANO SELECT, 15 / 14 / 13 synth dials); the golden takes them from the opt-in `NS4_LLE_PANEL=TICK,ID,DELTA` ([golden-audio](../research/golden-audio.md) s25) |
| `a_key_drives_the_synthetic_chips_and_idle_stays_silent` | the synthetic world sounds under a key, is silent without one, digests are finite |
| `the_same_run_twice_gives_the_same_pin` | the harness itself is deterministic |
| `every_tier_and_every_bus_equals_the_reference_for_every_scenario` | all four runnable scenarios: every engine tier row and the `AudioBus` / `ThreadedBus` 1..4 thread replays equal per chip, host and state; the uop engine took over 50 % of the steps. **The ARM tier rows are not evidence here**: `EchoArm` has no tiers (mutating `add_reg` in `nord-arm` leaves every `nord-lle` test green); ARM-tier equality is shown only on real firmware |
| `native_rows_are_listed_as_skipped_unless_their_feature_is_on` | the 8 non-reference tier rows are always listed; native rows say which cargo feature they need |
| `a_replay_that_differs_is_a_mismatch_not_a_pass`, `a_tier_that_never_ran_is_not_counted_as_equal`, `an_arm_tier_that_never_entered_a_superblock_is_not_counted_as_equal`, `replays_reproduce_..._tampered_stream` | the matrix fails on a different graph, a vacuous SHARC or ARM tier and a truncated message stream (negative controls) |
| `every_arm_tier_enters_superblocks_and_equals_the_baseline_here` (`arm_world_tests.rs`) | a real `Arm0` host reports superblock entries, so the ARM guard has a positive case; it does not exercise ARM arithmetic |
| `write_then_check_...`, `synthetic_write_refuses_the_default_pin_file_...` (`cli.rs`) | pin written, matched, absent for another length, mismatch reported; synthetic digests cannot overwrite the real pin file |
| `the_pinned_digests_match_...`, `every_tier_and_bus_equals_the_baseline_...` (`fw_tests.rs`) | with `NS4_LLE_DIR`: fails on a pin mismatch; without it prints `SKIPPED: NS4_LLE_DIR is not set` (visible without `--nocapture`; a failure under `NS4_LLE_GOLDEN_REQUIRE=1`); a set but unusable directory fails (`a_named_but_unusable_image_directory_fails_instead_of_skipping`). Engine tier rows run for `fx-chain` only (`tier_arm_tests` already compares every tier on the real boot); the other scenarios run the bus replays |
| `the_live_bridge_and_the_offline_engine_produce_identical_samples` (plugin) | host MIDI through `LleBridge` (offset, ring, drain) gives the same host buffer, engine digest and per-chip accepted ARM messages and output digests (a `Tap` on every chip) as the same events applied offline; finite, not silent. The ARM is the scripted `EchoArm` |
| `without_the_forwarded_events_the_live_run_differs` | negative control of the line above |
| `the_ring_and_drain_path_allocates_nothing_...`, `the_counter_sees_an_allocation` (plugin) | counting allocator armed around `forward_host_event` + `drain_stamped` into a preallocated sink: 0 calls; the positive control shows the counter counts. `scan_params` and `end_block` are not exercised there (no bound parameters, no attached backend); the real `process()` is counted in `nord-plugin/tests/lle_bridge.rs` |

**Real firmware** (OS v1.66 images, run once by hand, 2026-11-28, `lle_golden --dir ... --ticks 400 --matrix`): 5 loaded chips (FX 1 and 2, PNO core 1 and 2, ORG core 2; SY and SMP images are not loader streams for `ns4_dsp_ldr.py`, so those slots are absent); ARM messages accepted `pno1=6972 pno2=912 fx1=1844 fx2=1905`; every tier row and every bus row equal (a one-line mutation of the superblock `add_reg` made the `sb` rows `DIFFERS` and the replays stay `equal`, so the ARM rows do see the ARM tier); **every chip stream and the host buffer are silent** (peak 0; superseded 2026-12-04: that was the missing volume event and the piano EEPROM, see [golden-audio](../research/golden-audio.md) s6), so the pins fix engine and DSP state, not audio, until the engine produces sound ([lle-engine-run](../research/lle-engine-run.md)). Counts and the commands are in [golden-audio](../research/golden-audio.md).

**Not shown.** The threaded bus is not wired into `LleEngine` (section Threaded audio bus): its equality is shown by replaying the recorded ARM stream on `ThreadedBus`, not by running the engine on it. The live bridge test drives a synthetic engine on the engine side of the bridge (`take_engine_ends`): `LleEngine` is not `Send`, so no engine is attached as a backend and the audio callback does not run it. The engine allocates while it runs (documented above); the allocation checks cover `forward_host_event` and `drain_stamped` (this test file, with a positive control) and the real `process()` with an attached backend (`crates/nord-plugin/tests/lle_bridge.rs`), not the engine. Engine-side core writes (the SMP page refill through `core_mut`) are not replayed on the buses: a follow-up for `smp-key`. The threaded replays use interpreter nodes only. Host sample offsets are not applied inside a block yet (`LleInput::handle_event_at` falls back to `handle_event`): live and offline agree because both apply a block's events at its start.

## Precision

`Precision::{Exact, Fast}` is a constructor parameter. Only Exact exists (`ns4-lle3` has no f32 mode): `Fast` is accepted, runs Exact and `effective_precision()` says so.

## Determinism rules

* single thread, fixed order (ARM, route, passes), no wall clock in any decision; an OS scheduling policy (`runner/rt_sched`, [sharc-core](sharc-core.md)) may change timing but never a result;
* pass count from integer arithmetic; maps are `BTreeMap`;
* DSP and ARM state are pure functions of images and event stream (`Machine::state_hash`, bit-exact SHARC core);
* `digest()` = FNV-1a over host buffers, ARM state hash, routing counters **and the state of every DSP core** (`engine::core_digest` over each node's `core_mut()`: PC, step counter, register files, MODE1/2 and the data window `DM 0x90000..0x100000` (read with `dm_peek`); ASSUMED: nothing the passes write lives outside it, PM, L2 and SDRAM are not hashed); wall times (`Stats`, `node_ns`) are excluded. Test: `real_nodes_are_deterministic_and_the_digest_sees_dsp_state` runs real `CoreNode`s twice on a synthetic program and compares the full digest;
* the ARM budget per tick is part of the input: two budgets give two digests (`digest_parts` says which part moved: ARM state and the cores that received messages in other passes, not the silent host buffer). A comparison between budgets uses `delivery_digest` / `content_digest`;
* until a chip produces output the determinism result is "ARM state + DSP state + counters equal; audio all zero". It does not show that audio is reproducible;
* an error from ARM or a node is sticky: `step` keeps returning it, nothing runs on.

## Stubs and limits

Not real time; allocates while running (`Vec` in the bus and message queues); panel key map, OLED/LED, live-chip return layers, Fast precision, 48 kHz resampling, SY `epchain`, program-store wiring: not done. Default audio wiring (all tone chips into FX1, FX1 into FX2, FX1 and FX2 to host) is ASSUMED; FX2 stays silent in every run (output pointer is the DMA view `0x0A0B00C8`, stage chain is the null stub). FX1 outputs exact zero until a volume event writes `DM(0xB6518)` (`load::master_volume_message`).

## Threaded audio bus (`runner/threaded_bus/`)

Status: implemented and tested with synthetic nodes and two real `CoreNode`s; **not yet wired into `LleEngine`** (it still owns an `AudioBus`). Design, barrier points and the equality argument: [threaded-bus](../research/threaded-bus.md).

`ThreadedBus` runs the same graph as `AudioBus` (same `BusNode`s, routes, gains, host buffer) on worker threads and is bit-identical to `AudioBus::run_tick` whatever the thread timing: host sample bits, `underruns`, node `Level`s and `digest()` (FNV-1a over those, no wall time).

| Item | Rule |
|---|---|
| Threads | `Placement::PerNode` (default), `Threads(n)` (node `i` on thread `i % n`), `Groups(..)`, `Placement::balanced(weights, n)` (longest first). The result does not depend on it |
| Exchange | one pre-allocated SPSC ring per route (`depth + 1` entries of `slot_frames` frames, atomics only, no `unsafe`, no lock); an entry is one producer pass times the route gain; the consumer sums entries in route order into its FIFO, so every `f32` sum equals the single-thread sum |
| Hop | one tick (2 frames of a tone chip); FX nodes run every 2nd tick (`every()`), so their routes carry an entry every 2nd tick only |
| Epoch | each worker publishes `done = ticks completed`; a worker starts tick `t` when `gate > t` (`gate = min(done) + depth`, run-ahead of at most `depth` ticks) and after every producer worker has `done >= t` |
| Between runs | a run ends by routing its last tick into the node FIFOs (`drain_tick`), so `queued` and `push_input` between runs and after a stop equal those of `AudioBus` after the same ticks |
| Errors | a node `Err` or panic ends the run with the lowest `(tick, node)` failure, text `tick T node I: ...` as on the single-thread bus; host buffer = the ticks before it; the bus refuses further runs |
| Stop | `StopHandle::stop()` ends `run` at a tick boundary equal to the single-thread bus after that many ticks; `run` can continue |
| Telemetry | `RunTelemetry` / `ThreadStats`: per thread busy ns, wait ns, stalls, passes, ticks; wall ns of the run; `speedup_vs(serial_wall_ns)`, `ideal_speedup()`, `parallelism()`, `efficiency()`. Never part of the digest |
| Limits | nodes are `Send`; `in_frames()` / `every()` read once; `post` between runs only; a pass that produces more than `slot_frames` frames or fills a FIFO of `fifo_frames` is an error; the node's own `Vec<Frame>` per pass is still an allocation (follow-up `run_pass_into`); defaults `depth` 4, `slot_frames` 16, `fifo_frames` 1024 are ASSUMED |

Threading removes the serial sum of the cores (about 31.6 to 8.0 budget periods with 8 threads on the assumed weights) but not the slowest core, so it does not make the engine real time ([sharc-lle-realtime](../research/sharc-lle-realtime.md), D249).

## Scheduler job types and per-core message scripts (`ns4-lle4`)

The benchmark scheduler (`runner/pass_sched`, binary `lle_sharc_bench`) and the engine run the same five chips; a core is a `PassJob` and the job says how a pass starts and ends:

| Job | Chips | Pass | Messages | Ends |
|---|---|---|---|---|
| poll loop (default) | PNO 1 and 2, ORG 1 and 2 | mailbox write or Core1 receive interrupt, run to the poll pc | stored as `DM(word1) = word2` before the pass (`msg::deliver`) | back at the poll pc with the mailbox clear |
| poll loop + `FxDrive` | FX Core1, FX Core2 | as above, with the peer counter and ping selector written first | as above | as above |
| interrupt driven, `PassJob::isr = Some(IsrDrive)` (`pass_sched/isr.rs`) | SY1SY2 (`sy`), SMP (`smp`) | `SyModel::pass`: `SY_ISRS` (2) times FIFO reset interrupt (vector 13, up to the ISR's cap of queued pairs) + staging refill + audio interrupt (vector 17), one stereo frame each | queued in the model (`SyModel::send`), consumed through the command FIFO; no input refresh | every interrupt ran to its `RTI`; the first error stays in the model (`IsrDrive::take_error`) |

`PassJob::from_preset` chooses the job from the preset (`Preset::sy`, `Preset::smp`) and puts an ISR job on the interpreter whatever engine was asked (the uop and AOT passes are poll-loop passes). `IsrStats` (passes, frames, non-zero frames, non-finite words, peak, word-wise FNV-1a digest of every tapped word) is what a run reports for such a core: equal digests on two runs are bit-identical output. VERIFIED: one audio interrupt is one stereo frame (`sy-smp-audio.md` s3) and a pass of PNO core 1 is `audio_clock::FRAMES_PER_PASS` = 2 frames ([audio-clock](../research/audio-clock.md)); `SY_ISRS` is that constant. ASSUMED: SY1SY2 and SMP are run for the same pass period. The engine's own SY and SMP nodes (`SyNode`) are unchanged and run the same `SyModel`.

**Message scripts.** `tools/lle_core_scripts.py capture ... --out DIR` runs the real ARM firmware once (boot log of `arm_bulk_tables.py capture`, 800 load ticks, 300 idle ticks, key C4 held for 40 ticks) and writes per core `<stem>.script` (natural pass numbers), `<stem>.flat.script` (every message before pass 0; `lle_sharc_bench --core NAME=IMAGE,PRESET,SCRIPT` and `msg::parse_msg_text` read it) and `manifest.json`. Routing is the table of "Message routing" (L2 window stores go to core 2 as data word `byte >> 2`). The files are firmware traffic: git-ignored, never committed (D20, D128); only the generator and its synthetic-fixture tests are. PNO Core2 receives no message from the key (organ and piano program alike), so its "loaded pass with a key held" is the boot plus load script (19,420 messages, 6,378 steps per pass).

Evidence and numbers: [sharc-lle-realtime](../research/sharc-lle-realtime.md), section "Message scripts for every core and the sample chips as ISR jobs". Gated tests: `crates/nord-lle/tests/isr_chips.rs` (`NS4_LLE_DIR`, plus `NS4_LLE_DIR/scripts/` for the real-ARM cases).

## Image layout

See `crates/nord-lle/src/load/mod.rs`: `DIR/arm/{bank0_CODE.bin,bank0_SRAM.bin,eeprom.bin}`, `DIR/<PNO|ORG|SY|SMP|FX>/core<N>_sram.bin`. Images are read at run time and never committed (D20, D128).

## Acceptance (`ns4-lle5`)

| Criterion | State |
|---|---|
| unified `LleEngine`: ARM0, 5 DSP images, return path, SMP refill | composed and run end to end on local images; return path partial (two layers), refill tested synthetically only |
| pre-allocated, no alloc/lock/IO in `process_block()` | **not met**: offline engine, no `process_block` |
| CLI render smoke test | `lle_engine_run`: boots, renders, per-stage peak/RMS; `--sample FILE` binds a stand-in `.nsmp4` to every SAMPLE layer A/B/C ([lle-sy-layers-measured](../research/lle-sy-layers-measured.md)); ARM + DSP state deterministic; output all zero without the boot stream and the volume event ([lle-engine-run](../research/lle-engine-run.md)); with them an organ key gives a non-silent, deterministic host buffer ([lle4-live-audio](../research/lle4-live-audio.md), firmware-gated test `crates/nord-lle/tests/live_audio.rs`); a fault exits non-zero; `--boot-log FILE --volume N` replay the recorded boot stream and inject the volume event (audible organ), `--cc T:CC:V` sends a controller; `--library FILE.npno` serves a piano file to the ARM and binds it (`nord_lle::sound_bind`; the sound binds, the render is still silent, [a52-library-bind](../research/a52-library-bind.md)); `--library-second FILE.npno` adds a second entry through `select(core, id, 1)`, `--library-bind-after TICK` (default 900, not a measured improvement: bind at tick 0 gives the same audio, [a52-library-bind](../research/a52-library-bind.md) s6) binds after the firmware's setup ticks through `ArmHost::bind_piano`, `--library-layer A|B` picks the piano core object (stride `0x176C0`, EMPIRICAL), `--dsp-message TICK:PATH:COMM:WORD:VALUE` injects a diagnostic ARM-to-DSP message through the normal routing, `--no-dsp-ready` omits the ASSUMED GPIO/status ready hooks and `--trace-smp-voice` records the SMP voice-record window (OQ50, [a52-library-bind](../research/a52-library-bind.md) s5) |
| synthetic tests: lockstep scheduling, zero-alloc rendering | scheduling, routing, return, refill, determinism, fault: yes; zero-alloc: no |

### SMP to FX1 route (ASSUMED)

`load::default_routes` sends the SMP chip to FX1 through its own SPORT3B receive port (`Dest::NodePort`, `SMP_FX_PORT`, `AudioBus` and `ThreadedBus`), while PNO, ORG and SY use the 2D input blocks. The firmware's receive code reads SMP data from SPORT3B frames per `piano-receiver-scale.md` s1; the board wiring is not measured, the change applies to every program, and the frame slot order in `write_smp_tdm_frames` is ASSUMED. Without FX1 and FX2 every source, SMP included, goes to the host as before.

**Allocations (accepted).** The offline `AudioBus` and `ThreadedBus` allocate per pass for this route (the `port_frames` `Vec`, the `to_ports` `BTreeMap` and the `Vec` of ports in `exchange.rs`). Accepted: they belong to the offline engine, not to a real-time `process_block()` of the plugin path (see the rules in `.agents/rules/dsp-and-realtime.md`); removing them is a follow-up if the offline bus ever runs in real time.

**Digests.** No committed golden or `live_audio` digest has an SMP source: the `smp-key` scenario of `golden/scenario.rs` is `pending`, and `crates/nord-lle/tests/live_audio.rs` compares two runs of an organ key against each other and skips without local data, so the route change moves no committed digest (checked by reading those files).

## Program effect in FX Core1 (D455, opt-in)

`lle_engine_run --fx-reverb off|0..=11` (`nord_lle::fx_effect`). Default off.

| Value | Effect on the run |
|---|---|
| absent | unchanged engine |
| `off` | FX pool sizes and reverb line lengths served from the DSP images (`boot_pools`), stage pumps run from ARM tick 1,000 every 50 ticks (`fx_install_at`, ASSUMED schedule). Dry reference |
| `0..=11` | as `off`, plus `kRvbType` to the FX Core1 units L0, 1, 2, 4, 5 (`fx_unit_edit::apply_to`) |

Needs the v1.66 ARM image (else the run is refused), no `--no-arm`, no `--sample`. The dry reference differs from a run without the flag, because the pumps also install the amp rows and the PNO core 1 chain. Test `crates/nord-lle/tests/fx_effect.rs` (firmware-gated): tone chip digest equal, 0 against 5 reverb stage words to FX1, tail up more than 6 dB, held note within 0.5 dB. Numbers and open items: [lle-engine-fx-effect](../research/lle-engine-fx-effect.md).

## Flash file system images (D298)

`nord_lle::ffs_image` builds a mountable image at run time for a `FlashDevice` behind the SY or SMP AMI window: `Geometry` (`SY`: stride `0x8000` halfwords, header `0x40`, `0xFF80` data bytes; `SMP`: `0x10000`, `0x80`, `0x1FF00`), `lay_out(device, geometry, first_block, id, bytes)` (blocks keyed `(id, 0..n)`, byte swapped header halfwords, length-prefixed stream), `synthetic_file` (deterministic bytes, no vendor data) and `locate_all` (entry points by code signature, loud failure on another OS version). `nord_arm::machine::flash_service` holds the per-chip read service mailbox and checksum go word (SY `0xB6000/1`, claim `0x93DF6`, staging `0x93FF7`, go `0xB6510`; SMP `0xB637B/C`, staging `0x96000`, go `0x9409F`). Layout and evidence: [ffs-mount](../research/ffs-mount.md). Opt-in: nothing attaches a flash by default.

## SY output frame slots (D301, D312)

A sample voice adds its stereo output to the SY frame (`DM(0x93590)`, default `0x932CA`) at word `DM(rec+0x33)`; the ARM sets it to `2 x` the synth layer index (A 0, B 2, C 4). `SyModel::frame` taps words 0 and 1 (layer A) by default. `SyModel::sy_slots` (`sharc-live --sy-slots N`, 1..8, `runner/sy_slots.rs`) sums N stereo pairs; the default 1 is bit exact with the old tap.

On the hardware SY1SY2 (`SY/core1_sram.bin`, `0x1C0F68..0x1C1090`), six SPORT TX DMA channels (`DM(0x443)`/`0x447`/`0xC43`/`0xC47`/`0xC4B`/`0xC4F`, ping-pong TCBs `0x93592..0x935C1`) send consecutive 40-word (`0x28`) slices of the `0xF0`-word output frame (`0x932CA` / `0x933BA`); SPORT0A (`DM(0x443)`, TCBs `0x935B5`/`0x935B9`) carries words 0..5 (layers A, B, C). On FX Core 1 (`FX/core1_sram.bin`, `0x121394..0x121694`), the input stage sums the three 2D receive blocks (`0xC01BC`, `0xC01E4`, `0xC020C`) at `+0x00/+0x28/+0x50` -> `DM(0xC0458)` (layer A), `+0x08/+0x30/+0x58` -> `DM(0xC0460)` (layer B), and `+0x10/+0x38/+0x60` -> `DM(0xC0468)` (layer C), which feed synth rows 17..19.

`lle_system::enable_sy_layer_routes` (and opt-in `NS4_LLE_SY_LAYERS=1`, default off) enables `SyModel::tap_layers` / `SyNode` auxiliary output ports (`SY_LAYER_B_PORT`, `SY_LAYER_C_PORT`) and adds `PortRoute`s on `AudioBus` into `CoreNode` (`LAYER_B_FX_PORT` -> `base + 0x08`, `LAYER_C_FX_PORT` -> `base + 0x10`). `ThreadedBus::new_with_port_routes` mirrors auxiliary output `PortRoute`s on the multi-thread bus. In the golden harness, `golden/run.rs::replay` honors `NS4_LLE_SY_LAYERS=1` for both `AudioBus` and `ThreadedBus` (matching `LleEngine::new`), and `golden/fw.rs::fingerprint` includes `b"sy layers"` when enabled so opt-in pins never collide with default runs. Default routing is unchanged (layer A only). Evidence: [sample-sy-slots](../research/sample-sy-slots.md).

**Census config for layers B and C (opt-in, D400).** `tools/lle_sy_layers_census.py` plays the 41 `sample_bc` programs of `lle-silent-causes.csv` in `sy-key` twice (flag off, `NS4_LLE_SY_LAYERS=1`) and compares the host with the native render at note 60. A program with a Sample on layer B or C needs: scenario `sy-key`; the flag; one `.nsmp4` bound to every SAMPLE layer (stand-in, `arm/sample.nsmp4`); no `.npno` (a piano layer needs `smp-key`, absent here); the layer gain from the firmware's own FX1 rows (`(v/127)^2`), which reaches the harness only through the replayed boot log, so the log is captured with the program in the EEPROM (`--program-boot-log`, `tools/arm_bulk_tables.py capture --eeprom`). Result: 41 of 41 have a host signal and a comparison, the flag moves the host for 39 (peak +0.1 to +3.3 dB), two piano programs do not move (open). Levels are presence and relative numbers (one stand-in sample on every layer, no piano), not parity. Plain census output is unchanged (test pins `plan`, `TICKS`, `GROUP_ORDER`). Evidence: [lle-sy-layers-census](../research/lle-sy-layers-census.md), data `lle-sy-layers-census.csv`.

## Synth voice path stand-ins (D341)

Opt-in `lle_engine_run` options, off by default, see [lle-synth-voice-path](../research/lle-synth-voice-path.md):

| Option | Effect | Tag |
|---|---|---|
| `--master-clock` | hooks the one-word SPI read `0xC0011B60` (`Hook::DspReadWord`) and feeds PNO core 1 `DM(0xB0164,0xB0166,0xB0168,0xB016A)` into the ARM return shadow each tick, so the arp pattern player runs | ASSUMED (v1.66 literal address, shadow copy instead of a live return) |
| `--synth-tap` | adds the moved synth channel records `DM(0xC1F89 + 0x36c)`, c = 0..7, to the pno2/org2 output frames (2:1 average, unity gain) | ASSUMED mix |
| `--keep-boot-ports` / `NS4_LLE_BOOT_PORTS=1\|true\|yes` | read only by `lle_engine_run` (not `Arm0::boot` / golden worlds) and rejected when combined with `--boot-log` (would double-deliver words); calls `SysBus::capture_real_ports()` before `Machine::boot_system()` so boot-recall EMIFA DSP port writes (`0xC011BA3C -> 0xC011BD60..84 -> 0xC0017088`, including program synth cutoff/envelope words) remain queued in `SysBus::messages` and drain to the DSPs on tick 1 without needing `--boot-log` (D352, [lle-boot-recall-ports](../research/lle-boot-recall-ports.md)). `FirmwareWorld::fingerprint_with_flags` appends `b"boot_ports"` when set. Default off. | EMPIRICAL (local-only run: `lle_engine_run --dir C:/tmp/llesy-noarpA --ticks 6000 --runs 1 --note-on 1500:43:100 --note-off 5500:43 --keep-boot-ports --volume 127 --synth-tap --wav out.wav` -> `0xe02e9=0xdc000000`, `0xe02f5=0x3f152a55`, peak 40.0 Hz, 63.65% below 60 Hz) |
| `NS4_LLE_SYNTH_TAP=1\|true\|yes` (D390) | read by `lle_golden` (`golden::synth_tap`, `World::synth_tap`): after the engine is built `run_engine` calls `set_synth_voice_tap(["pno2","org2"])` (the names the world has) and `replay` sets the same tap on the `Send` nodes, so the golden, replay and census paths use the tap `--synth-tap` gives `lle_engine_run`. `FirmwareWorld::fingerprint_with_flags` appends `b"synth_tap"` only when set, so every default pin and digest is unchanged. Strict parse (`boot_ports::parse_env`), default off, no CLI flag. **Unity gain stand-in: peaks and levels with it are not parity numbers and do not rank programs; only shape is meaningful.** Census config `tap` of `tools/lle_program_census.py` (`--tap`, `--tap-only`, lane `pno2`), table `tools/lle_synth_tap_census.py` | ASSUMED mix (as `--synth-tap`); EMPIRICAL census ([lle-synth-tap-census](../research/lle-synth-tap-census.md)) |
| `--probe NODE:ADDR:COUNT`, `--arm-peek`, `--arm-count`, `--return-log N` | read-only measurement | tooling |
| `--dump-msgs DIR` | also writes `unrouted-CHIP-coreK.msgs` for each `(chip, core)` without a node (D343, `Router::keep_unrouted`) | tooling |

**Layer gain, pan, FX (D343, [lle-synth-layer-gain-path](../research/lle-synth-layer-gain-path.md)).** The tap is before the layer gain: FX core 1 multiplies the pno2 output by `(v/127)^2` (VERIFIED, ratios within 0.1 % of the law). No layer pan exists in the program record; the arp step pan is the lane select inside the voice record. The program cutoff and filter envelope words are part of the ARM's boot recall and reach the chips through the replayed boot log, so that log must be captured with the program EEPROM (`tools/arm_bulk_tables.py capture --eeprom`); with a blank-EEPROM log the layer A spectrum is broadband, with the right one its peak is 40 Hz (Boxxx). `tools/lle_layer_probe.py` reproduces both checks.

## Census configs and scenario routing (D395)

`tools/lle_program_census.py` plays every factory program on `pno-key` (config `plain`), organ programs also with the opt-in stand-ins (`route`) and sample programs on `sy-key` (`sy`). The opt-in `smp` config (`tools/lle_smp_census.py`, default off, no change to `lle_golden`, the golden pins or any native default) adds the scenario each program needs:

| Layers sounding at key 60 (scene I) | Scenario | Ticks | Needs |
|---|---|---|---|
| any piano layer | `smp-key` | 6,000 | the program's layer A `.npno` as `arm/piano.npno` (named by `ns4 render-patch --backup`, `Sounds:` line), the SMP bus tap (`SMP_BUS_TAP`, ASSUMED stand-in) |
| a Sample on synth layer A, no piano | `sy-key` | 12,000 | one stand-in `.nsmp4` for every layer (ASSUMED, not a parity claim) |
| anything else | `pno-key` | 12,000 | |

The rule is `lle_census_routing.scenario_for` (unit tests in `tools/tests/test_lle_census_routing.py`), not a list. Status of a row: `compared` when the lane chip (`smp` or `sy`) or the host is audible and a band comparison exists, `lle_silent`, `no_npno` (piano layer A does not resolve to a backup `.npno`), `audible_no_compare`. Result and the cause table: [lle-smp-census](../research/lle-smp-census.md) (93 piano and 28 sample-A programs all compare; piano native minus LLE at the lane median +7.3 dB, presence and relative only). The SMP bus is a stand-in and the piano bound is layer A only (17 programs have a layer B piano). Open: the synth key handler sends no key word `DM(0xC1DCC + slot)` for the analog layer of Ghost Melody and Memory Glitch (OQ83).

## Firmware routing of the tone chips into the FX cores (D482, opt-in)

`lle_engine_run --fx-routing firmware` (`nord_lle::fw_route`, `LleEngine::set_fw_routing`) replaces `load::default_routes` for the FX input. Default `assumed`: unchanged digests.

| Item | Rule | Status |
|---|---|---|
| Plan | Parsed from `{PNO,ORG,FX}/core1_l2.bin`: three 2D transmit sets, three split receive rings | VERIFIED |
| Delivery | Before an FX core 1 pass, each source's newest transmit half goes to the receive half FX core 1 reads; even wire words to core 1, odd to core 2 | split VERIFIED, timing ASSUMED |
| Blocks | ORG core 1 `+0x00`, ORG core 2 `+0x28`, PNO core 2 `+0x50` | PNO EMPIRICAL, ORG ASSUMED |
| PNO core 1 | `0x0A2xxxxx` window writes go to PNO core 2 after its pass | VERIFIED path |
| FX core 2 | 8 output words to FX core 1 at the same strip offset | ASSUMED timing |
| Host | FX core 1 only; SMP serial port unchanged; SY not routed | |

It is refused together with core aliases and strip transmits. `BusNode::detach_input` stops a core node taking main input frames; `port_frames` keeps its auxiliary ports fed. Findings and limits (samples silent, FX core 2 and ORG inputs zero in every run, the signal enters an ungated input and gets no program reverb): [lle-fx-routing](../research/lle-fx-routing.md).

