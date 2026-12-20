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
| A13 (`ns4-llab`) | `nord-arm::machine::dsp_return::{VOICES, STATE_BASE, STATE_STRIDE, IDLE_STATES, BUSY_STATES}` | **Upgraded `ASSUMED` -> `VERIFIED`** | Exported as `pub const` and cross-checked against `nord_sharc::runner::live_sy` by `crates/nord-lle/tests/assumption_cross_checks.rs::sy_return_constants_match_live_sy_and_engine`. |
| A12 (`ns4-llab`) | `nord-arm::machine::dsp_return::SY_CHIP` (`3`) | **Kept `ASSUMED` (cross-checked)** | Matches `nord_lle::engine::SY_COMM` in `sy_return_constants_match_live_sy_and_engine`, but round 30 (`lle-fx-stage-install.md`) only verifies comms 0..=2; independent identification of comm 3 is still open. |
| A21 (`ns4-llab`) | `nord-lle::smp_refill::{STROKE_TABLE, STROKE_SIZE, CHANNELS_AT, NSTROKES_AT}` | **Upgraded `ASSUMED` -> `VERIFIED`** | Checked against **38/38 `.npno` files** in `Nord Stage 4 Factory Restore RevK v1.66.ns4b`: **20,008/20,008 strokes** valid, strictly monotonic, `< file_size`, and aligned to `1022 * channels` from `GRID_ORIGIN = -148` (0 errors; command below). |
| A05 (`ns4-lla5`) | `nord-lle::clock::{PASS_NUM, PASS_DEN}` | **Split: arithmetic `VERIFIED`, oscillators `ASSUMED`** | Exact rational equality `PASS_NUM / PASS_DEN == MASTER_CLOCK_HZ / FRAME_DIVISOR / FRAMES_PER_PASS / TIMER_HZ` checked by `assumption_cross_checks.rs::pass_ratio_matches_exact_master_clock_arithmetic` and `clock::tests::the_ratio_is_the_derived_audio_clock_over_the_arm_tick`. Physical 24 MHz and 44.444 MHz crystals remain `ASSUMED` (hardware measurement). |
| A22 (`ns4-llac`) | `nord-lle::engine::DM_HASH` (`0x90000..0x100000`) | **Gap pinned by test (no digest change)** | `assumption_cross_checks.rs::core_digest_covers_dm_hash_but_not_sdram_window` proves mutating `DM_HASH.start` changes `core_digest` while mutating `SDRAM_BASE` (`0x0800_0000`) does not. Expanding `DM_HASH` is deferred to avoid changing golden digests in this audit PR. |

### Reproducible command for A21 (`smp_refill.rs`)

```bash
uv run python -c "
import struct, zipfile
p = r'C:\dev\nord-stage-4-emulator\.reference\Nord Stage 4 Factory Restore RevK v1.66.ns4b'
STROKE_TABLE, STROKE_SIZE, CHANNELS_AT, NSTROKES_AT = 0x756, 0x76, 0x64A, 0x64C
CNSP_BASE, PAGE_BYTES, GRID_ORIGIN = 0x2C, 1022, -148
total_strokes = grid_ok = non_mono = oob = 0
with zipfile.ZipFile(p) as z:
    npnos = [n for n in z.namelist() if n.lower().endswith('.npno')]
    for name in npnos:
        fsize = z.getinfo(name).file_size
        with z.open(name) as f:
            hdr = f.read(STROKE_TABLE + 2500 * STROKE_SIZE)
        ch = struct.unpack_from('>H', hdr, CHANNELS_AT)[0]
        n = struct.unpack_from('>H', hdr, NSTROKES_AT)[0]
        unit = PAGE_BYTES * ch
        prev = -1
        for k in range(n):
            at = STROKE_TABLE + k * STROKE_SIZE
            off = CNSP_BASE + struct.unpack_from('>I', hdr, at + 8)[0]
            if off >= fsize: oob += 1
            if off <= prev: non_mono += 1
            prev = off
            if (off - GRID_ORIGIN) % unit == 0: grid_ok += 1
            total_strokes += 1
print(f'files={len(npnos)} total_strokes={total_strokes} grid_aligned={grid_ok} non_monotonic={non_mono} oob={oob}')
"
```

Observed output (2026-12-20): `files=38 total_strokes=20008 grid_aligned=20008 non_monotonic=0` (and earlier bounds check across all 38 files: `SUMMARY: 38/38 OK, 0 bad`).

## 3. Already verified since the 2026-11-28 audit plan

- **A15 (`core/timer.rs`)**: `START_LATENCY`, `STOP_LATENCY`, and the one-cycle-per-instruction discrepancy model are already tagged `VERIFIED` against the CCES ADSP-21489 simulator (`cycle_measured.rs`, `core_measured.rs`).
- **A16 (`core/sdram.rs`)**: `BASE`, `WORDS`, `LOADER_BASE` are already tagged `VERIFIED` against CCES `ADSP-21571-memory.xml` (`tools/check_cces_archdef_plus.py`, [cces-archdef-check](cces-archdef-check.md)). Only zero-latency timing remains `ASSUMED`.
- **A17 (`runner/live_presets.rs`)**: the `0x3108xxxx` CGU/RCU boot gate words and `0x28xxxxxx` SHARC0/1 L1 alias addresses are already tagged `VERIFIED` against CCES headers ([dsp-boot-gate-registers](dsp-boot-gate-registers.md)).
- **A20 (`nord-lle/src/input.rs`)**: MIDI CC 64 / 66 / 67 / 11 are already `VERIFIED` for the MIDI path ([pedals-firmware](pedals-firmware.md)).

## 4. Remaining `ASSUMED` groups on the LLE output path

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

- **Zero-risk retags completed:** `dsp_return.rs` (5 constants) and `smp_refill.rs` (4 constants) now carry `VERIFIED` tags backed by executable checks (`assumption_cross_checks.rs` and the 38/38 `.npno` factory-bank scan). `dsp_return::SY_CHIP` stays `ASSUMED` until comm 3 is independently verified.
- **Several items from the 2026-11-28 plan are already closed** (`timer.rs`, `sdram.rs` mapping, `live_presets.rs` CGU/RCU gates, `input.rs` MIDI CCs); the remaining open `ASSUMED` tags genuinely require either hardware measurement (A01/A05/A06/A08), external datasheets/TRMs (A03/A18), or multi-day DSP/ARM analysis (A02/A04/A07/A14).
- **Golden digests stay bit-identical** because `core_digest` was not altered; the SDRAM blind spot is pinned by a unit test so a future PR cannot lose track of it.

## Follow-ups

1. Run a static reach scan across `target/DSP/*.bin` for `ns4-llaa` (A14) to tag unreached SHARC forms and isolate reached ones for CCES 21571 probes.
2. Read `DM(0x92196)` and `DM(0x9219A)` from the SY image after init to settle `IDLE_MASK` / `RELEASE_MASK` in `dsp_return.rs`.
3. In a dedicated PR, decide whether to include SDRAM/L2 in `core_digest` (`ns4-llac`, A22) and regenerate golden digests.
4. Keep `ns4-lla1`..`ns4-lla9` open for the hardware-measured, TRM-backed, and DAI/SRU topology work listed in section 4.
