# Research: assumption audit of the LLE path (execution pass)

- **Checked:** 2026-12-20 (`origin/main` `4366ff9f7`)
- **Sources:** `crates/nord-arm`, `crates/nord-lle`, `crates/nord-sharc` (`git grep -n ASSUMED`, `git grep -n NS4_LLE_`), local read-only data: `C:\dev\nord-stage-4-emulator\target\fw_unpacked`, `C:\dev\nord-stage-4-emulator\target\DSP`, `C:\dev\nord-stage-4-emulator\.reference\Nord Stage 4 Factory Restore RevK v1.66.ns4b`, prior audit plan [lle-assumptions-audit](lle-assumptions-audit.md) (2026-11-28), [pedals-firmware](pedals-firmware.md), [dsp-boot-gate-registers](dsp-boot-gate-registers.md), [arm-tick-budget](arm-tick-budget.md), [arm-poll-census](arm-poll-census.md), [keybed-link](keybed-link.md), [cces-archdef-check](cces-archdef-check.md).
- **Question:** Which `ASSUMED` constants (and `NS4_LLE_*` environment flags) remain under `crates/nord-lle`, `crates/nord-sharc`, and `crates/nord-arm` that the LLE audio output depends on; which ones can be settled now by local data or cross-crate checks without changing audio behaviour or defaults; and what evidence would settle the rest?

Tags follow `.agents/rules/provenance-in-code.md`. No audio behaviour, default value, or golden digest is changed by this pass.

## 1. Inventory summary

`git grep -n ASSUMED -- crates/nord-lle crates/nord-sharc crates/nord-arm` returned **373 lines** at `4366ff9f7`:

| Crate | Lines | On LLE output path | Excluded (speed / JIT / tests / guards / unreached peripherals) |
|---|---:|---:|---:|
| `crates/nord-arm` | 108 | `cpu/`, `mem.rs`, `machine/{boot,dsp_return,flash_dev,flash_service,hooks,i2c,layout,library,mod,panel,poll,regs,sysbus,uart}.rs` | `machine/sb/**` (superblock tiers, ~31 lines), `machine/consumer.rs` (1) |
| `crates/nord-lle` | 53 | `arm.rs`, `clock.rs`, `core_alias.rs`, `engine.rs`, `fx_install_at.rs`, `keybed.rs`, `load/mod.rs`, `return_feed.rs`, `route.rs`, `sample_bind*.rs`, `smp_refill.rs`, `sound_bind.rs`, `strip_tx.rs`, `tick_budget.rs` | `arm_tier.rs`, `arm_wwatch.rs`, `golden/**`, `tier_fixtures.rs`, `tests/sy_pitch_writer.rs` |
| `crates/nord-sharc` | 212 | `audio_clock.rs`, `core/{bitfifo,branch_ext,cycle_costs,dag_modes,float*,interrupts,memory,moves,multifunction,multiplier,pcstack,reg_moves,sdram,shifter_bits,stacks,sysregs,vectors,window}.rs`, `core/periph/{epchain,epdma,mod,sec}.rs`, `runner/{audio_bus*,fx_run,live_presets,live_smp,live_sy,lle_system,msg,system}.rs` | `aot2/`, `bin/`, `core/aot*`, `core/uop/**`, `cpu_clock.rs`, `core/periph/{dma,glue,ringdma,spi2,spi_boot}.rs`, `runner/{live_flash,pass_sched,rt_sched,threaded_bus,uop_pass,uop_report}`, `visa/` |

`NS4_LLE_*` environment flags found in the three crates (all opt-in, default off unless noted):
`NS4_LLE_ARM_WWATCH`, `NS4_LLE_ARM_WWATCH_FILE`, `NS4_LLE_ARM_CALLS`, `NS4_LLE_BOOT_POOLS`, `NS4_LLE_CORE_ALIAS`, `NS4_LLE_FX_EDIT`, `NS4_LLE_CC`, `NS4_LLE_DM_DUMP`, `NS4_LLE_DIR` (runtime image directory, not a behaviour flag), `NS4_LLE_FIR_ACCEL`, `NS4_LLE_FX_DUP`, `NS4_LLE_LEGACY_UNPACED`, `NS4_LLE_SY_LAYERS`.

## 2. Settled or upgraded in this pass

| Audit row / Bean | Item | Status | Evidence / check |
|---|---|---|---|
| A13 (`ns4-llab`) | `nord-arm::machine::dsp_return::{VOICES, STATE_BASE, STATE_STRIDE, IDLE_STATES, BUSY_STATES}` | **Kept `ASSUMED` (consistency tested)** | Consistency tested against `live_sy` by `crates/nord-lle/tests/assumption_cross_checks.rs::sy_return_constants_match_live_sy_and_engine`; `IDLE_STATES`/`BUSY_STATES` cite `sy-smp-audio.md` s3 with no image-backed check, and `live_sy::{REC_BASE, VOICES}` have no standalone firmware check. Confirm with a recorded ARM image scan. |
| A12 (`ns4-llab`) | `nord-arm::machine::dsp_return::SY_CHIP` (`3`) | **Kept `ASSUMED` (consistency tested)** | Matches `nord_lle::engine::SY_COMM` in `sy_return_constants_match_live_sy_and_engine`, but round 30 (`lle-fx-stage-install.md`) only verifies comms 0..=2; independent identification of comm 3 is still open. |
| A21 (`ns4-llab`) | `nord-lle::smp_refill::{STROKE_TABLE, STROKE_SIZE, CHANNELS_AT, NSTROKES_AT}` | **Upgraded `ASSUMED` -> `VERIFIED`** | Checked against **38/38 `.npno` files** in `NS4_FACTORY_BACKUP` (`Nord Stage 4 Factory Restore RevK v1.66.ns4b`) by `uv run python tools/check_npno_strokes.py`: **20,008/20,008 strokes** valid, strictly monotonic, `< file_size`, and aligned to `1022 * channels` from `GRID_ORIGIN = -148` (0 errors; command and full output below). |
| A05 (`ns4-lla5`) | `nord-lle::clock::{PASS_NUM, PASS_DEN}` | **Kept `ASSUMED` (arithmetic cross-checked)** | `MASTER_CLOCK_HZ`, `FRAMES_PER_PASS`, and `TIMER_HZ` are themselves `ASSUMED`; integer ratio equality is cross-checked by `clock::tests::the_ratio_is_the_derived_audio_clock_over_the_arm_tick` and `assumption_cross_checks.rs::pass_ratio_matches_exact_master_clock_arithmetic`. |
| A22 (`ns4-llac`) | `nord-lle::engine::DM_HASH` (`0x90000..0x100000`) | **Gap pinned by test (no digest change)** | `assumption_cross_checks.rs::core_digest_covers_dm_hash_but_not_sdram_window` proves mutating `DM_HASH.start` changes `core_digest` while mutating `SDRAM_BASE` (`0x0800_0000`) does not. Expanding `DM_HASH` is deferred to avoid changing golden digests in this audit PR. |

### Reproducible command for A21 (`smp_refill.rs`)

```bash
NS4_FACTORY_BACKUP="<path to Nord Stage 4 Factory Restore RevK v1.66.ns4b>" \
  uv run python tools/check_npno_strokes.py
```

The script reads the fixed header (`STROKE_TABLE` bytes) and then `n * STROKE_SIZE` bytes per `.npno` (no 2,500-stroke cap; exits 0 with `SKIPPED` if the bank is absent).

Observed output (2026-12-20):

```text
files=38 max_strokes=2196 total_strokes=20008 grid_aligned=20008 non_monotonic=0 oob=0 bad_ch=0
```

## 3. Already verified since the 2026-11-28 audit plan

- **A15 (`core/timer.rs`)**: `START_LATENCY`, `STOP_LATENCY`, and the one-cycle-per-instruction discrepancy model are already tagged `VERIFIED` against the CCES ADSP-21489 simulator (`cycle_measured.rs`, `core_measured.rs`).
- **A16 (`core/sdram.rs`)**: `BASE`, `WORDS`, `LOADER_BASE` are already tagged `VERIFIED` against CCES `ADSP-21571-memory.xml` (`tools/check_cces_archdef_plus.py`, [cces-archdef-check](cces-archdef-check.md)). Only zero-latency timing remains `ASSUMED`.
- **A17 (`runner/live_presets.rs`)**: the `0x3108xxxx` CGU/RCU boot gate words and `0x28xxxxxx` SHARC0/1 L1 alias addresses are already tagged `VERIFIED` against CCES headers ([dsp-boot-gate-registers](dsp-boot-gate-registers.md)).
- **A20 (`nord-lle/src/input.rs`)**: MIDI CC 64 / 66 / 67 / 11 are already `VERIFIED` for the MIDI path ([pedals-firmware](pedals-firmware.md)).

## 4. Remaining `ASSUMED` groups on the LLE output path

The ARM tick budget and ARM environment rows are updated in section 5.

| Area / Bean | Remaining `ASSUMED` items | What settles it |
|---|---|---|
| ARM tick budget (`ns4-lla1`, A01) | `tick_budget.rs::{TIMER_HZ, CPU_HZ, CYCLES_PER_TICK, LEGACY_TICK_INSNS, HARDWARE_TICK_INSNS}`, `arm.rs::TICK_INSNS`, `boot.rs::CHUNK` | Bootloader PLL0 writes or scope measurement of SPI clock / CPI on the unit (OQ47, OQ48); owner decision on D268 default flip. |
| Keybed & UART (`ns4-lla2`, A02) | `keybed.rs` (228 MHz UART clock, 31250 baud, 24 kHz timer), `uart.rs` (IIR/LSR bits beyond bit 0, DIN vs keybed), `panel.rs` | Keybed peripheral protocol & hardware capture (OQ52). |
| ARM environment (`ns4-lla3`, A03/A18/A19) | `cpu/{arm,mod}.rs` (`CTR`, `MIDR`), `mem.rs` (RWX pages), `sysbus.rs` (RTOS tick addr, GPIO map, polled windows), `regs.rs` (14), `poll.rs` (4), `i2c.rs` (4), `flash_dev.rs` (13), `boot.rs` (`LOAD_BASE`, `SRAM_BASE`, `RAM_SIZE`, `FAKE_SIZE`, `PAD`, `HIGH_PAGE`, `HEAP_BASE`) | TI AM1705/AM1808 TRM PDF check per register; firmware write-split constant for EEPROM page size (OQ51). |
| DSP return & binding (`ns4-llab`, A12/A13/A23/A24) | `dsp_return.rs::{READN_MAX, IDLE_MASK, RELEASE_MASK}` and immediate service completion; `engine.rs::SMP_COMM`; `route.rs::DM_WORDS`; `load/mod.rs` (image names, FX/SY no-periph, default routing); `sound_bind.rs`, `sample_bind*.rs`, `return_feed.rs`, `core_alias.rs`, `strip_tx.rs`, `fx_install_at.rs` | Live SY init read of `DM(0x92196/0x9219A)`, `AccessLog` census per preset, `router.skipped == 0` over a full run, `comm` log at `0xC006CA48`. |
| Topology & bus (`ns4-lla4`, A04/A09) | `audio_bus.rs`, `audio_bus_node.rs`, `lle_system.rs`, `system.rs`, `load/mod.rs::default_routes` (which tone feeds which SPORT, Core1->Core2, DAC core, hop latency) | Full DAI/SRU + SPORT DMA descriptor decode from all 5 DSP loader images (`target/DSP/*.bin`) and/or board schematic. |
| SY/SMP & FX handshake (`ns4-lla7`, `ns4-lla9`, A07/A10/A11/A17) | `live_sy.rs` (FIFO reset/batch, staging refill, `DEFAULT_PACE`), `audio_bus_sy.rs` (2 ISRs/pass), `live_smp.rs::ring_half` (toggle timing), `fx_run.rs` (`FxPeer`, `PING_VALUE`, `out_sign`, `OutLoc`), `epchain.rs`, `epdma.rs`, `sec.rs`, `periph/mod.rs`, `live_presets.rs` (peer store values, boot lengths) | Full `epchain` SY model against user sample bank; read live Core1 `DM(0xB0141)` vs `FxPeer`; disassemble ORG `0x12717C..0x12717F`; silicon/trace for SEC0 CSID arbitration. |
| SHARC semantics (`ns4-llaa`, A14) | `core/{bitfifo,branch_ext,dag_modes,float*,moves,multifunction,multiplier,pcstack,reg_moves,shifter_bits,stacks,sysregs,vectors,window,memory}.rs` | Static reach scan across the 5 DSP images (`target/DSP/*.bin`) + CCES 21571 simulator probes for reached forms (OQ37). |
| Host edge (`ns4-lla8`, A08) | Host float scale / clip, resampling to host rate, analog stage | Verified DAC conversion at host edge + resampler; calibrated hardware capture for analog dBu gain. |
| Digest coverage (`ns4-llac`, A22) | `engine.rs::DM_HASH` excludes SDRAM/L2 and PM | Separate PR updating `core_digest` and regenerating golden digests. |

## Implications

- **Zero-risk retags completed:** `smp_refill.rs` (4 constants, verified by `tools/check_npno_strokes.py` on 38/38 factory `.npno` files) is upgraded to `VERIFIED`. `dsp_return::{SY_CHIP, VOICES, STATE_BASE, STATE_STRIDE, IDLE_STATES, BUSY_STATES}` and `clock::{PASS_NUM, PASS_DEN}` remain `ASSUMED` with consistency tests.
- **Several items from the 2026-11-28 plan are already closed** (`timer.rs`, `sdram.rs` mapping, `live_presets.rs` CGU/RCU gates, `input.rs` MIDI CCs); the remaining open `ASSUMED` tags genuinely require either hardware measurement (A01/A05/A06/A08), external datasheets/TRMs (A03/A18), or multi-day DSP/ARM analysis (A02/A04/A07/A14).
- **Golden digests stay bit-identical** because `core_digest` was not altered; the SDRAM blind spot is pinned by a unit test so a future PR cannot lose track of it.

## Follow-ups

1. Run a static reach scan across `target/DSP/*.bin` for `ns4-llaa` (A14) to tag unreached SHARC forms and isolate reached ones for CCES 21571 probes.
2. Read `DM(0x92196)` and `DM(0x9219A)` from the SY image after init to settle `IDLE_MASK` / `RELEASE_MASK` in `dsp_return.rs`.
3. In a dedicated PR, decide whether to include SDRAM/L2 in `core_digest` (`ns4-llac`, A22) and regenerate golden digests.
4. Keep `ns4-lla1`..`ns4-lla9` open for the hardware-measured, TRM-backed, and DAI/SRU topology work listed in section 4.

## 5. P0 rows A01, A03, A18, A19 (beans `ns4-lla1`, `ns4-lla3`)

- **Checked:** 2026-12-21 (`origin/main` `667382ef`)
- **Sources:** AM1705 data sheet SPRS657F (`sha256 f2c16110…`), AM17x TRM SPRUH94D (`sha256 63616b98…`), both downloaded to `.reference/ti/`, never committed; OS v1.66 and v1.68 updates (containers and unpacked banks git-ignored).
- **Question:** which `ASSUMED` values of the ARM side can be settled from these, and does the lane output move when a remaining one is changed?

### 5.1 How sensitivity was measured

`tools/lle_sensitivity.py` changes one value in a scratch worktree, rebuilds, and runs `lle_engine_run` (OS v1.68, formatted EEPROM, 4,000 ticks, note 60 on at tick 1,500, off at 3,000) and `arm-poll-census` (1,900 ticks). Raw results: [lle-sensitivity-v168.tsv](data/lle-sensitivity-v168.tsv).

| Word | Meaning |
|---|---|
| none | messages, delivery order and content, host buffer and all eight DSP core digests equal the baseline |
| none (ARM hash) | the same, but the ARM state hash differs |
| boot only | only the boot instruction count differs |
| moved | the listed parts differ. A delta, not a cause, and not a statement about the hardware |

**Limit:** the host buffer is silent in this run (no boot stream), so "host unchanged" says nothing about audio. The evidence is the ARM message stream and the DSP core digests over 4,000 ticks of boot, one key on and off.

### 5.2 Retagged (now `VERIFIED`)

| Item | Where | Check |
|---|---|---|
| `TIMER_HZ` 24,000 | `tick_budget.rs` | v1.66 and v1.68 store `PRD34 = 1000`, leave `TCR.CLKSRC12` = 0 (`AUXCLK`), and write `CFGCHIP2` with the USB PHY reference = `AUXCLK`, declared 24 MHz. `the_firmware_declares_a_24_mhz_auxclk_and_divides_it_by_1000` (needs `NS4_ARM_CODE_168`, `NS4_ARM_SRAM_168`). The crystal is not measured |
| PSC0 / PSC1 bases, `MDSTAT`, `MDCTL`, `SYSCFG0`, `CFGCHIP2`, `PHYCLKGD`, USB0 `CTRLR` and `RESET`, SPI1 `SPIBUF` address, I2C0 base, offsets and flag bits, `ICPDIN` bit order, GPIO base and stride | `regs.rs`, `i2c.rs`, `sysbus.rs`, `tools/arm_i2c.py`, `tools/arm_boot.py` | `python tools/check_am17x.py`: 64/64 rows agree |
| `LOAD_BASE`, `SRAM_BASE`, `HIGH_PAGE` | `boot.rs` | segment `target_address` in the OS container (`ns4 inspect --verify`) and data sheet table 3-2 (`check_am17x.py`) |

Corrections found on the way: `ICPDIN` bit 0 is SCL and bit 1 SDA (the comment had them swapped; the value 3 is unchanged). `0x01E26048` is `IN_DATA23` (GPIO banks 2 and 3), not "bank 1". The unidentified block at `0x01D04000` is **McASP1** (`+0x1C` `PDIN`, bit 26 = ACLKX1 pin; `+0xC0` `XSTAT`, bit 5 = `XDATA`). PSC0 module 13, which the boot enables and waits for, is the **PRUSS**.

### 5.3 Still `ASSUMED`, with sensitivity

| Value (where) | Change tried | Lane | What would settle it |
|---|---|---|---|
| `LEGACY_TICK_INSNS` / `TICK_INSNS` 200,000 | 19,000 / 15,625 / 12,500 | moved: message count (15,335 to 15,332), order, content, cores pno1, pno2, org1, org2, smp, fx2 (not sy, fx1); [digests](data/lle-sensitivity-tick-budget-v168.txt) | OQ47 and the owner's decision on D268 |
| same | 8,333 | moved as above, also the message count (15,335 to 15,326) | OQ47 |
| `CPU_HZ` 456 MHz, `CYCLES_PER_TICK`, `HARDWARE_TICK_INSNS` | used only by `--tick-budget hardware`; 375 MHz is the 15,625 row | none at the default budget | OQ47. Corroboration: part suffix `4` = 456 MHz grade; `SYSCLK2` = ARM / 2 is fixed; UART divisor 456 gives 31250 baud only at 228 MHz (UART2 = DIN port is itself `ASSUMED`) |
| `CHUNK` 200,000 | 100,000, 400,000 | boot only | boot-loop granularity; no hardware counterpart |
| `BOOT_BUDGET` 1.5 G | 300 M | none | a bound only |
| **`tick_step` 5,000 (boot time per tick read)** | 1,000 | **moved: content, order, cores pno1, pno2, org1, org2, fx1, fx2** | OQ84 |
| same | 20,000 | none (ARM hash) | OQ84 |
| **`PAD` `[1,1,1,0,0]`** | all 0 | moved: order | OQ85 |
| same | all 1 | none (ARM hash) | OQ85 |
| `SPIBUF` reads 0 | reads 1 | moved: content, order, cores pno1, fx1, fx2 | DSP replies on SPI1 (OQ51) |
| `ZeroR5` (`spi_count_check`) | `r5 = 1` | moved: message count, content, order, core pno1 | OQ85 |
| same | stub removed | none | |
| `POLL_LIMIT` 40 | 20, 80 | boot only | breaker heuristic; replaced by device models (OQ51) |
| `POLL_VALUES` | first two swapped | boot only | OQ51 |
| `STATE_MASK`, `GPIO_BANKS` | `0x7`, 4 | none | |
| `RAM_SIZE`, `FAKE_SIZE`, `HEAP_BASE` | doubled / moved | none | harness address space |
| `PDIN_IDLE` 3 | 7 | none (ARM hash) | board pull-ups |
| `CP15_CACHE_TYPE`, `CP15_ID` | 32 KB encoding, r0p0 | none | ARM926EJ-S TRM or a read on the unit. The data sheet agrees on 16 KB + 16 KB |
| EEPROM `PAGE` 128 | 64, 256 | none (no store in this run) | the firmware's write split (OQ51) |
| `mem.rs` all pages RWX | not a value | not measured | MMU tables; the harness skips the MMU enable |
| `DEVICE_WINDOWS`, `TICK_ADDRESS`, `MD_END` | not tried | not measured | `DEVICE_WINDOWS` covers the data sheet ranges; `TICK_ADDRESS` is a firmware literal |
| PRU bytes, McASP1 `PDIN` / `XSTAT`, GPIO pin (`poll.rs` `ALLOW`) | leave-one-out, [arm-poll-census](arm-poll-census.md) s3 | boot hangs or slows without them | PRU program, schematic (OQ51) |

Not in the default lane run, so not measured: `flash_dev.rs` and `library.rs` (no flash is attached), `uart.rs` `IIR` / `LSR` bits (row A02, `ns4-lla2`), `dsp_return.rs` (rows A12 / A13, `ns4-llab`), `GpioReady` / `StatusReady` (sound bind only), `tools/arm_flash_model.py`.

### 5.4 Stubs

Hits are over boot plus 1,900 ticks (`arm-poll-census`, v1.68; v1.66 counts are identical).

| Stub | Real function | Hits | Change tried | Lane |
|---|---|---:|---|---|
| `flow_control` returns 1 | DSP link flow control wait | 31,851 | returns 0 | none |
| `operator_new` bump allocator | C++ heap | 101,576 | heap base moved | none (ARM hash) |
| `mmu_enable_mcr` skipped | CP15 MMU enable | 1 | stub removed | boot only |
| `dsp_download` returns 0 | DSP image download | 1 | returns 1; removed | boot only |
| `spi_download_block` returns 0 | send a block, poll the DSP status | 4 | returns 1 | none |
| same | | | removed | **run fails (engine exit 1)** |
| `logger` returns 0 | variadic log (kind 8 blinks forever) | 88,464 | returns 1 | none |
| `board_config_query`, `*r2 = 0` | board configuration read | 2 | `*r2 = 1` | none |
| `spi_transfer` / `DspRead` | SPI master transfer, DSP replies | 30,021 | boot answer 1 | **run fails (engine exit 1)** |
| `spi_count_check` `r5 = 0` | transfer count test | 24 | see 5.3 | |
| `board_attach` present | board probe | 1 | not present | boot only |
| null calls return 0 | 25 calls into unmapped low memory | 25 | return 1 | none (ARM hash) |
| `event_insert`, `text_measure` | UI event queue, text width | 0 | not installed in the lane (`prepare_system` removes them) | |

### 5.5 Device words read

The census reads 90 distinct words. All lie in blocks of data sheet table 3-2: EDMA3 CC, PSC0, PLL0 (`0x01C110E4`, reset type), SYSCFG, Timer64P0, I2C0, PRUSS, SPI0, McASP1 and its AFIFO, UART2, USB0, SPI1, GPIO, EMIFA CS2 and CS3. Only the words of [arm-poll-census](arm-poll-census.md) s3 were ever forced; the others read plain memory or a board model.

### 5.6 Commands

```bash
python tools/check_am17x.py            # am1705.pdf and spruh94.pdf in .reference/ti/
```

```bash
NS4_ARM_CODE_168="$PWD/target/fw168/bank0_CODE.bin" NS4_ARM_SRAM_168="$PWD/target/fw168/bank0_SRAM.bin" \
  NS4_ARM_CODE_166="$PWD/target/fw166/bank0_CODE.bin" NS4_ARM_SRAM_166="$PWD/target/fw166/bank0_SRAM.bin" \
  cargo test --release -p nord-lle --lib declares_a_24_mhz
```

```bash
git worktree add ../sens HEAD
python tools/lle_sensitivity.py --tree ../sens --images target/lle168 --out sens.tsv
```

## 6. SY voice return constants (A12, A13)

- **Checked:** 2026-12-22.
- **Sources (local, never committed):** OS v1.66 `target/fw_unpacked/bank0_CODE.bin` and the SY1SY2 image inside it.
- **Question:** can the firmware answer the `ASSUMED` constants of the DSP to ARM return model? They come first after the P0 rows because the ARM allocates voices from these words.

| Item | Result | Evidence |
|---|---|---|
| `IDLE_MASK` `0x92196`, `RELEASE_MASK` `0x9219A` | `VERIFIED` | zeroed by the frame loop; stored to at `0x1C07C9` and `0x1C0848` |
| `VOICES` 56, `STATE_BASE` `0x92414`, `STATE_STRIDE` `0x38` | `VERIFIED` | loop count, record pointer minus 18, `M5` of the SY image |
| `STATE_*` codes, `live_sy::STATE_WORD` | `VERIFIED` | ARM literal words; `REC_BASE + 0x14` equals the loop's state base |
| Which states are idle or busy (`IDLE_STATES`, `BUSY_STATES`) | `ASSUMED` | read from the SY stage listing; no reproducible check |
| `SY_CHIP` 3 | `EMPIRICAL` (one run) | the ARM sends those state codes to comm 3, the fourth downloaded image |

```bash
python tools/check_sy_return.py
```

No value changed, so no output moves. Follow-up 2 of this note (read the masks after init) is replaced by this check.

### Still open: when the release bit appears

The model sets the bit when the ARM sends prepare (`0x1C07CD`). The SY does not: stage `0x1C0811` moves to the release stage `0x1C083C` only when a per voice counter exceeds `0x52` (`IF GT COMP` at `0x1C0821`). The ARM polls the bit before it goes on, so the real delay shifts the start of a restarted voice. The delay in frames depends on two record words the ARM and SY set per voice and was **not** derived. `DspReturn::sy_release` stays `ASSUMED`.

