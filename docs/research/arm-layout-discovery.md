# ARM0 layout discovery (OS v1.66 and v1.68)

- **Checked:** 2026-11-28
- **Sources:** local files `Update Nord Stage 4 OS v1.66.zip` and `v1.68.zip` (downloaded into the git-ignored `.reference/`, `python tools/nord_os_urls.py`; the v1.68 zip is 7,213,093 B, sha256 `f5c82273869e615cc9ae346bcdd906a80d27aad47c8c4097de5fd354b0be39e7`, equal to the value of [os-1-68-vs-1-66](os-1-68-vs-1-66.md)); `ns4 firmware info`, `ns4 inspect --verify --unpack`, `arm-layout show`, `arm-lle-bench`, `tools/arm_steady.py` on `unicorn` 2.1.4; code `crates/nord-arm/src/machine/layout/`, `tools/arm_layout.py`; [os-1-68-vs-1-66](os-1-68-vs-1-66.md), [os-update-input](os-update-input.md), [arm0-rust-runtime](arm0-rust-runtime.md), D257
- **Question:** can the ARM0 harness find its own firmware addresses in any OS image, so that v1.66 and v1.68 (and the next update) take one code path, and what breaks on v1.68?

Only sizes, hashes, addresses and counts are recorded; no firmware bytes (D20, D128). The anchor table stores 64-bit window hashes, not instruction words.

## 1. The two containers (VERIFIED, re-run on the downloaded files)

| | v1.66 | v1.68 |
|---|---|---|
| `.exe` size | 12,770,968 B | 12,770,944 B |
| container offset in the `.exe` (RCDATA 101) | `0x79CB30` | `0x79C330` |
| container length | 4,037,080 B | 4,038,888 B |
| fnv1a64 of the container | `5fd75f195e3671be` | `61eb4b85d225b702` |
| version byte (`+0x21`) | `0xA6` | `0xA8` |
| `bank0_CODE.bin` length / fnv1a64 | 5,499,504 B / `fdf294f708de52ef` | 5,500,432 B / `d920a0f658818463` |
| checksums of the six segments (`ns4 inspect --verify`) | all `OK` | all `OK` |

The offset is found by the same header scan that `ns4 firmware info` uses (`0x20` header, `size0 + 0x20 == offset1`); the container was cut with `python -I` at the offset and length above, hashed independently in Python (equal to `ns4 firmware info`), then unpacked with `ns4 inspect --unpack`. The `bank0_CODE.bin` hashes are the keys of `layout/known.rs`.

## 2. Inventory of hard-coded v1.66 ARM addresses (before this change)

Every address is an ARM0 `bank0_CODE` address (`0xC0000000` base). "How found" is how the number first came out; none of them was read from the image by code.

| Where | What | How found |
|---|---|---|
| `crates/nord-arm/src/machine/layout.rs` (now `layout/known.rs`) `V166`, `V168`: 23 addresses plus a 4 entry init array | flow control, `operator new`, MMU `mcr`, DSP and SPI download, logger, board query, event insert, text measure, SPI transfer / count check / read 2 / read 4, application thunk, main loop, panel detect and wait ranges, board attach (functions); port object cell, comm table, AINTC table (data) | `V166`: disassembly and runs of the Unicorn harness; `V168`: `tools/fw_addr_map.py` (masked windows) |
| `crates/nord-arm/src/machine/boot.rs`, `panel.rs:35`, `machine/mod.rs:120` | default `Layout::V166` for a machine with no image (synthetic tests), detect range default | inherited |
| `tools/arm_emu.py:41,45,48` | `FLOW_CONTROL`, `PORT_OBJECT_PTR`, `COMM_TABLE`; `INIT_ENTRY` `:42` | VERIFIED notes in the file (disassembly) |
| `tools/arm_boot.py:50-56` | `APP_THUNK`, `LOGGER`, `SPI_DOWNLOAD_BLOCK`, `DSP_DOWNLOAD`, `BOARD_CONFIG_QUERY`, `MMU_ENABLE_MCR`, `OPERATOR_NEW` | disassembly |
| `tools/arm_boot_full.py:35,42,45,50,53` | `INIT_ARRAY` (4), `EVENT_INSERT`, `TEXT_MEASURE`, `SPI_TRANSFER`, `SPI_COUNT_CHECK` | disassembly of `__rt_lib_init`, runs |
| `tools/arm_steady.py:31,45` | `MAIN_LOOP`, `IRQ_TABLE` | run to the main loop, handler table read |
| `tools/arm_panel.py:37,43` | `DETECT_RANGE`, `WAIT_LOOP` | disassembly |
| `tools/arm_dsp_return.py:32,34` | `SPI_READ4`, `SPI_READ2`, `SPI_READN`, `COMM_TABLE` | disassembly |
| 59 more `tools/arm_*.py` (65 of the 88 files hold literals; 769 `0xC0xxxxxx` literals in all, 519 distinct per file) | probe addresses: functions and record cells of one experiment each (for example `arm_piano_load.py` 38 literals, `arm_zone_map.py` 28, `arm_keydown.py` 26, `arm_master_level.py` 25) | one-off disassembly for the finding each script reproduces |
| `crates/nord-tools/src/bin/arm_sb_bench/report.rs:101` | `0xC00A_0248` as sample data of a report test | v1.66 main loop, test data only |
| `crates/nord-lle`, rest of `crates/nord-arm` | none: only `0xC0000000` as the load base of synthetic programs | |
| `crates/nord-core` (not in this change) | Bass `A` lines (`dm_text::OS_V168`), WAVE registry first guess `0xC02FD4B0`, fonts | scans exist for registry and fonts; Bass lines are bean `ns4-c6kq` criterion 2 |

The 27 addresses of the first four rows are the ones the boot needs. Only these are made discoverable; the probe scripts keep their own literals and are v1.66 only (section 6).

## 3. Discovery (what was built)

`Layout::resolve(bank0_CODE)` (`crates/nord-arm/src/machine/layout/`):

| Step | Rule |
|---|---|
| mask | each word: ARM `B`/`BL`/`BLX` offset (bits 27-25 = `101`) cleared; words in `0xC0000000..0xC0600000` or `0x80000000..0x80100000` (literal pool addresses) replaced by a wildcard (EMPIRICAL: the masks of `tools/fw_addr_map.py`) |
| window hash | `sum mask(w[pos+j]) * B^j` modulo 2^64, `B` = the FNV 64 prime (ASSUMED, any odd constant); prefix sums make every window O(1), a scan is O(image) |
| `code` anchor | the unique window; the address is its first word. 20 of them, 8 words each except `spi_read4` and `spi_read2` (64) |
| `cell` anchor | 4 windows that start at `ldr rX,[pc,#imm]`; the cell is the literal; the loads that match must agree, at least 2 must be found |
| init array | the unique run `[0xC00002A4, f1, f2, f3]` of aligned in-image addresses (the array `__rt_lib_init` walks) |
| unknown image | `LayoutError::NotFound` lists every field and why (`not found`, `matches N places`, `witnesses disagree`); a real-size image makes `Machine::prepare` stop with `Stop::UnknownImage` and `Machine::stop_reason` returns the text |
| known image | the table of `known.rs` is keyed by the `fnv1a64` of `bank0_CODE`; a discovered address that differs from it is `LayoutError::Disagrees`; a field the anchors cannot find is taken from the table (`Source::Mixed`) |

The anchor table (`anchors.txt`, 35 lines, hashes only) is generated by `cargo run --release -p nord-tools --bin arm-layout -- anchors <v1.66 bank0_CODE.bin> <v1.68 bank0_CODE.bin>`: the shortest window that is unique in both images and lands on the table address of each. `arm-layout show <bank0_CODE.bin>` prints the discovered layout and compares it with the table. The same table and hash are read by `tools/arm_layout.py` (numpy); `arm_emu.ArmEmu` calls `arm_layout.bind`, which (unlike the Rust `Machine`, which refuses an unreadable image) prints the reason on stderr and keeps the v1.66 addresses for an image of real size that cannot be resolved, because the Python unit tests build synthetic blobs of several MB (`strict=True` raises); it rebinds the harness constants of `arm_emu`, `arm_boot`, `arm_boot_full`, `arm_steady`, `arm_panel` and `arm_dsp_return`.

### Evidence

| Check | Result | Command / test |
|---|---|---|
| discovery on both real images | all 27 fields equal the reference tables, `Source::Discovered` | `arm-layout show` on both `bank0_CODE.bin`; `real_images_resolve_to_their_reference_tables_by_discovery` |
| leave one out | anchors generated from v1.66 alone find the v1.68 addresses, and the other way round (windows are not tuned to the pair) | `anchors_made_from_one_real_image_find_the_other_one` |
| table is current | the shipped `anchors.txt` equals what the generator writes | `the_shipped_anchor_table_is_what_the_generator_writes` |
| Rust equals Python | the sorted `(field, address)` lists of `arm-layout show` and `python tools/arm_layout.py show` are identical on both images | `diff` of the two outputs; Python test `test_real_images_give_the_reference_addresses` |
| independent hash | the hash of a 5 word window is pinned in Rust and recomputed with plain Python integers | `scan.rs` pin test, `test_the_hash_equals_the_rust_pin_and_a_plain_int_computation` |
| a changed function | clobbering the first word of `logger` in the v1.66 image gives `NotFound` naming `logger: window of 8 words not found` | `a_real_image_with_a_changed_function_is_refused_or_survives_by_the_table` |
| synthetic images | planted functions, witnesses and init array at moved positions with other branch offsets and pool addresses: found; missing, ambiguous, split-vote, lost-witness and absent-array cases refused or tolerated as designed | `layout/tests.rs`, `tools/tests/test_arm_layout.py` |

Limits: the two images are close relatives (a recompile), so passing both does not prove the 8-word windows survive a larger refactor; the reference tables remain the fallback for those two and a failure is reported field by field. The leave-one-out test is the strongest evidence available with two versions. The cross-check against `V168` is not independent of the method: `V168` was mapped with the same masks. The independent evidence is the boot (section 4).

## 4. Boot of v1.68 against v1.66 (counters only, no timings)

Rust harness, `arm-lle-bench <image> <sram> <eeprom>` with an **erased** 256 KB EEPROM image (all `0xFF`, no program, no factory settings; not the factory image of the earlier notes, so the instruction counts differ from the 232,822,686 of [arm0-rust-runtime](arm0-rust-runtime.md)). Both runs read the unpacked files; `arm-lle-bench` also reads the `.exe` directly now (section 5) with identical counters. The ARM0 image of each version was loaded through `Layout::resolve`; the instruction counts are virtual instructions.

| Counter | v1.66 | v1.68 |
|---|---|---|
| stop | `StopPc` at `0xC00A0248` (main loop) | `StopPc` at `0xC00A029C` (main loop) |
| virtual instructions to the main loop | 516,022,542 | 516,022,543 |
| executed / skipped by idle skipping | 514,863,781 / 1,157,181 | 514,864,064 / 1,156,899 |
| wait-loop interrupts | 6 | 6 |
| null calls (guarded) | 25 | 25 |
| auto-mapped pages / `wfi` / mode changes | 4,413 / 0 / 0 | 4,413 / 0 / 0 |
| messages per phase (load / idle / key1 on / key1 off / key8 on / key8 off) | 15,296 / 3 / 3 / 3 / 3 / 3 | 15,296 / 3 / 3 / 3 / 3 / 3 |
| dropped messages / pending words / DSP return reads | 0 / 0 / 0 | 0 / 0 / 0 |
| timer interrupts injected while the I bit was set | 0 | **1** |
| digest of the message lists (differs: includes the `pc`) | load `6179cb04...` | load `a87b21ad...` |

Faults: none. Neither image faulted or stopped anywhere else than the main loop; every message count of the six phases is equal. Difference: **one timer interrupt was injected while the guest had IRQs masked in v1.68, none in v1.66.** The injection is by instruction count (every 200,000, ASSUMED), so a recompiled kernel can place a critical section across a tick; it is not a fault, nothing else differs in the counters, but which tick and which routine was not traced (open, section 6). The wall times and the queue latency figures of the tool depend on the host and are not compared.

Unicorn harness (`tools/arm_steady.py CODE SRAM --insns 1500000000`, `arm_emu.ArmEmu` with `arm_layout.bind`): v1.66 stops at `0xC00A0248`, v1.68 at `0xC00A029C`, both after about 433,000,000 counted instructions, no error, 762 null calls in both. A first v1.68 run stopped at `pc=0xC00A0248` **because the script run as `__main__` was not rebound** (the v1.66 address happens to lie inside v1.68 code); `arm_layout.bind` now rebinds a harness script that runs as `__main__` and `test_bind_rewrites_a_script_that_runs_as_main` covers it.

## 5. Bench tools take a firmware path

`nord_tools::arm_bench::load_arm_images(code, sram)` reads either the raw `bank0_CODE.bin` / `bank0_SRAM.bin` or, when the first argument is an OS update (`.exe`, `.dmg`, a `.zip` with one, or the container), the `bank0` `CODE` and `SRAM` segments of it (`-` for `sram`). Used by `arm-lle-bench`, `arm-tail-bench`, `arm-rt-bench` and `arm-sb-bench`; the three file arguments are otherwise unchanged. Check: `arm-lle-bench "Update Nord Stage 4 OS v1.68.exe" - eeprom.bin` prints the same boot counters as the unpacked files (section 4); test `an_os_update_gives_the_unpacked_images` (`NS4_ARM_UPDATE_166` / `_168`, `NS4_ARM_CODE_xxx`, `NS4_ARM_SRAM_xxx`; returns early when unset).

**For PR #706 (`lle-gates`, not touched here):** `lle_gates/args.rs` (`--fw` defaults to `target/fw_unpacked`, lines 82 and 221-225 join `bank{N}_CODE.bin` / `_SRAM.bin`) should call `nord_tools::arm_bench::load_arm_images` so that `--fw` may be an OS update file of any version; `lle_gates/arm.rs` and `arm_sb.rs` hold no firmware address (only the synthetic `0xC000_0000` program) and need nothing. The report header should print `Machine::layout.image_hash` and `layout.version` (0 for an image outside the tables) so a number is tied to the image it was taken on. `Cargo.toml` of `nord-tools`: this change adds one `[[bin]]` (`arm-layout`) next to `arm-lle-bench`, a textual conflict is possible there.

## 6. What is not done

- The 59 probe scripts keep their literals; `arm_layout.bind` prints a note on stderr when the image is not v1.66. Porting them needs a per-script address search, for example the `fw_addr_map.py` windows turned into anchors, one at a time (the scripts reproduce single findings, [arm-fw-emulation](arm-fw-emulation.md)).
- The timer interrupt injected with the I bit set in v1.68 (section 4) is not traced.
- Key, program-load and edit message paths of v1.68 are not compared: the EEPROM was erased, so no program was stored (as in [os-1-68-vs-1-66](os-1-68-vs-1-66.md) s8). The factory restore archive (`Nord Stage 4 Factory Restore RevK v1.66.ns4b`) was downloaded into `.reference/` but not used: the program-store image needs the Unicorn `arm_store.py` run.
- `nord-core` Bass `A` lines (`dm_text::OS_V168`) and the update-file status check of bean `ns4-c6kq` stay open.
- Not run: `cargo test` with the real-firmware env vars on the whole workspace beyond the tests named above; the SHARC side (images identical).

## Implications

- The ARM0 harness no longer needs a hand table for a new recompile of this firmware family: `Layout::resolve` finds the addresses, or says which ones it cannot.
- v1.68 boots to its main loop like v1.66 with equal message counts; the only counter that differs besides addresses is one masked-interrupt injection.
- A table per version is only a cross-check and a fallback now (`layout/known.rs`); a new version needs no table when its anchors are found.

## Follow-ups

- Run `arm-layout show` on each future update; if it reports missing fields, regenerate `anchors.txt` with `arm-layout anchors` from the old and the new image.
- Trace the masked-interrupt injection (`irq_while_masked`) of v1.68 with the program store image.
- Port probe scripts as they are needed, with anchors instead of literals.
