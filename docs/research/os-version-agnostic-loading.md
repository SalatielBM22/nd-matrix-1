# OS version agnostic loading (v1.66 and v1.68)

> **Update 2026-12-20:** the probe scripts of s4 are ported for v1.68 (table, translation and verification in [arm-probe-scripts-v168](arm-probe-scripts-v168.md)); follow-up PR 2 is done, PR 1 was done earlier (the sound bind reads `m.layout`).

- **Checked:** 2026-12-07, against `origin/main` @ `d9ad27ce5`.
- **Sources:** local files `.reference/Update Nord Stage 4 OS v1.68.zip` (7,213,093 B, sha256 `f5c82273869e615cc9ae346bcdd906a80d27aad47c8c4097de5fd354b0be39e7`, equal to the value recorded in [os-1-68-vs-1-66](os-1-68-vs-1-66.md); not downloaded again), `Update Nord Stage 4 OS v1.66.exe` (sha256 `bea7c3b8110b414f9ae5d6eeb4acaf2236f4d071bf761502645defba40b1c048`), the v1.44 to v1.64 zips; `target/fw_unpacked/` (v1.66) and `target/fw168/unpacked/` (v1.68) from `ns4 inspect --verify --unpack`; `tools/ns4_dsp_images.py`, `tools/fw_addr_map.py`, `tools/arm_bulk_tables.py`, `cargo test -p nord-core --lib`; [os-1-68-vs-1-66](os-1-68-vs-1-66.md), [arm-layout-discovery](arm-layout-discovery.md), [firmware-derived-data-inventory](firmware-derived-data-inventory.md), D294.
- **Question:** which firmware-derived inputs of the Rust and Python code hold on OS v1.68, which are fixed to v1.66, and how should loading become independent of the OS version?

Only sizes, hashes, addresses and counts are recorded; no firmware bytes (D20, D128). Earlier notes already compared the containers and the ARM layout; this note adds what they left open (Bass, Farfisa, Leslie, runtime tables, the ARM to DSP traffic) and the inventory of what is still fixed. Nothing under `b3_bass_fw`, `farfisa_fw` or `fw_leslie` was edited.

## 1. Comparison, item by item

All hashes are fnv1a64 of the bytes named (VERIFIED, ran here, Python 4-line loop over the unpacked files).

| Item | v1.66 | v1.68 | Result |
|---|---|---|---|
| Container (fnv1a64) | `5fd75f195e3671be` | `61eb4b85d225b702` | changed (+1,808 B) |
| `bank1_CODE` / `bank1_SRAM` / `bank1_ARM0` | `f504e446dd5911d8` / `eacca49d9ace6d14` / `de8abaec0e9684b0` | same | identical |
| `bank0_CODE` | `fdf294f708de52ef` (5,499,504 B) | `d920a0f658818463` (5,500,432 B) | changed (ARM recompile, +928 B) |
| `bank0_SRAM` / `bank0_ARM0` | `a88774ebd09805af` / `19fb2a6736902087` | `0b31367d63239d56` / `5fe6b369a30f3c0b` | changed (100 and 3 bytes, unexplained, see os-1-68-vs-1-66 s2) |
| SHARC FX image (164,880 B) | `e173d3a2aba21128` @ `0x44667C` | `e173d3a2aba21128` @ `0x446A1C` | moved `+0x3A0` |
| PNO image (288,804 B) | `93a90987406b56b3` @ `0x46EA8C` | `93a90987406b56b3` @ `0x46EE2C` | moved `+0x3A0` |
| ORG image (296,656 B) | `c19dcfa6e837e682` @ `0x4B52B0` | `c19dcfa6e837e682` @ `0x4B5650` | moved `+0x3A0` |
| SY1SY2 image (121,844 B) | `4f8706e1d6a9518f` @ `0x4FD980` | `4f8706e1d6a9518f` @ `0x4FDD20` | moved `+0x3A0` |
| SMP image (44,596 B) | `3ed4ce6f83e666dc` @ `0x51B574` | `3ed4ce6f83e666dc` @ `0x51B914` | moved `+0x3A0` |
| Bass processor `0x121BBE..0x12261D` and Farfisa routine `0x122B85..0x122EF5` | inside PNO | inside PNO | identical (SHARC short word addresses, so independent of the container offset) |
| Bass DM items (`KEEP`, 25 ranges) | PNO loader SRAM plus 53 `A` ranges of ARM rodata | same words | identical content; the 53 `A` ranges sit `+0x368` (51) and `+0x3A0` (2) later (`dm_text::OS_V168`) |
| Farfisa DM items (`KEEP`, 5 ranges) | PNO loader SRAM, no `A` lines | same | identical |
| Leslie pages (`0x1256AD`, `fw_leslie_data_a/b/c.rs`) | PNO image plus ARM sent words of the boot | PNO image identical; ARM sent words identical (s2) | identical |
| ARM image addresses (27, `Layout`) | `V166` | `V168`, all found by `Layout::resolve` | moved (by up to about 1.4 KB, not a constant delta) |
| Tables read at runtime: WAVE registry, fonts | `0xC02FD4B0` | `0xC02FD850` | moved, found by scan (46 tables, 17 fonts) |
| Embedded class C tables, spot check | `bank0_CODE@0x2CA2C0` (128 `f32`), `@0x2F9EE8` (4 x 4 `f32`) | bytes equal at `+0x398` and `+0x3A0` | identical content, **different deltas inside one image** |

The last row is the reason a fixed offset delta cannot be the design: rodata below `0x2B6000` moves `+0x368`, around `0x2CA2C0` `+0x398`, from `0x2D8644` `+0x3A0`. A third update may use three other deltas.

### Older updates (new here)

PNO and ORG are the same image in several versions: `ns4_dsp_images.py` on `bank0_CODE` of each update, fnv1a64 prefix of each image (VERIFIED, ran).

| OS | FX | PNO | ORG | SY1SY2 | SMP |
|---|---|---|---|---|---|
| 1.44 | `530f07e2` | `a3a5e9ce` | `e4fc5dc0` | `4f8706e1` | `e32de7d0` |
| 1.46 | `530f07e2` | `498a9ed2` | `2aa4671d` | `4f8706e1` | `e32de7d0` |
| 1.52 | `530f07e2` | `ab749525` | `391447ec` | `4f8706e1` | `3ed4ce6f` |
| 1.54 | `20b6f209` | `d0555a62` | `c19dcfa6` | `4f8706e1` | `3ed4ce6f` |
| 1.60, 1.62 | `96ed1ad8` | `93a90987` | `c19dcfa6` | `4f8706e1` | `3ed4ce6f` |
| 1.64, 1.66, 1.68 | `e173d3a2` | `93a90987` | `c19dcfa6` | `4f8706e1` | `3ed4ce6f` |

So the Bass, Farfisa and Leslie code (PNO) is the same from v1.60 to v1.68, and all five DSP images are the same from v1.64 to v1.68. The SHARC side did not change since v1.64.

## 2. The ARM to DSP traffic is the same on v1.68

The Bass `A` lines, the Leslie boot state and the class C tables hold words the ARM sends to the DSPs. os-1-68-vs-1-66 compared only message counts (the digest includes the `pc`). Here the payloads are compared.

`tools/arm_bulk_tables.py capture` (Unicorn, `uv run --with unicorn --with numpy`) boots the ARM and writes the DSP message log. On v1.68 the script **crashes** unmodified (`KeyError: 3223592024` = `0xC0241C58`, a v1.66 literal that `arm_layout.bind` does not rebind). For the comparison a scratch copy outside the repo (`C:/tmp/r68/tools/arm_bulk_tables.py`) had five literals replaced by the addresses `tools/fw_addr_map.py` gives (`0xC001C6A0`→`0xC001C710`, `0xC0241C58`→`0xC0241FC0`, `0xC0240548`→`0xC02408B0`, `0xC0066E64`→`0xC0066EB0`, `0xC0094EA0`→`0xC0094EF4`).

| Comparison (v1.66 against v1.68) | Result |
|---|---|
| Messages in the log | 96,111 and 96,111 |
| Phase `boot` (80,815 messages), as sequence, `pc` ignored | identical |
| Phases `settle 3` to `settle 7` | identical |
| Whole log as multiset, `pc` and phase ignored | **identical** |
| `settle 1` / `settle 2` | 4,401 / 6,487 against 4,399 / 6,489: two FX messages (`0xb0c22`, `0xb0c23`, core 2) fall into the next window; the windows are cut by instruction count |
| Eight generated message scripts (`fx_core1/2`, `org_core1/2/l2`, `pno_core1/2/l2`) | byte for byte identical (fnv equal, sizes 76,978 to 654,720 B) |
| Bulk table senders (dm word, count, fnv, source region) | identical (`0x95471` x32, `0x9549D` x60); only the source address differs (`0xC027C10C` against `0xC027C474`, the `+0x368` shift) |

Evidence: the Python comparison of the two local capture directories `C:/tmp/bulk66` and `C:/tmp/bulk68` (13,947,846 B logs each, 92 s and 95 s runs). So every ARM sent word the DSP machines receive at boot is the same in v1.68; the Bass `A` words are the same (also checked by the Bass fingerprint). The Leslie data and the class C tables are covered **only where their words appear in this traffic**; this note does not trace each embedded table to captured messages, so for the class C tables it establishes only the two byte for byte spot checks of s1, and the rest is not established. This is a boot and settle comparison on an erased EEPROM: program, key and edit traffic is not compared (open since os-1-68-vs-1-66 s8).

## 3. Real file tests on both versions

`NS4_WAVE_TABLES=<file> cargo test --release -p nord-core --lib -- organ:: oled_font synth::fw_wave firmware dsp_image fx::tests_fw_leslie` (own `CARGO_TARGET_DIR`):

| File | Result |
|---|---|
| `Update Nord Stage 4 OS v1.66.exe` | 612 passed, 1 failed |
| v1.68 `.exe` (cut from the zip with `python -I zipfile`, sha256 `75f3b686...a4f`) | 612 passed, 1 failed |

The failure is the same on both: `render_opts::tests::firmware_routing_is_the_default_and_legacy_routing_turns_it_off`. It **passes without the env var** (run alone, `1 passed`): the test reads the process environment, so setting `NS4_WAVE_TABLES` for the whole run changes its answer. Not a v1.68 effect; a test hygiene item. The Bass and Farfisa `the_real_update_file_builds_the_verified_image_and_rows` tests are in the passing set for both files (the Bass fingerprint `0x9aa822f71830282f` matches, so `OS_V168` selects the right offsets). The Leslie tests need no file: their words are embedded.

## 4. Inventory of fixed firmware addresses and layout constants

Classes: **sig** = found in the image by a code signature or a scan; **table** = found through a per-version table, with a guard; **fixed** = literal of v1.66, no guard.

| Where | What | Class | v1.68 |
|---|---|---|---|
| `nord-arm/src/machine/layout/` (`anchors.txt`, `known.rs`) | 27 ARM addresses of the boot | sig (8 and 64 word masked windows; table as fallback) | works, all found |
| `nord-core/src/dsp_image` (`image_of`, `ldr`) | five DSP images, `bank0_CODE` of any container | sig (pointer and length chain scan, no offsets) | works |
| `synth/fw_wave_tables.rs` | WAVE registry | sig (layout scan) | works |
| `oled_font/locate.rs` | 17 UI fonts, bar font | sig (table scan) | works |
| `b3_bass_fw/image.rs` `GEN`, `PROC`, `B3`, `KEEP` (25 ranges) | SHARC short word addresses in the PNO image | fixed, but the PNO image is identical v1.60 to v1.68; guard: row counts, word count, fnv `IMAGE_FNV` | works |
| `dsp_image/dm_text.rs` `OS_V168`, `KNOWN_SHIFTS` | byte offsets of the 53 Bass `A` ranges in `bank0_CODE` | table (two entries: v1.66 as written, v1.68), picked by `IMAGE_FNV` | works; a third version needs a third table |
| `farfisa_fw/image.rs` `ENTRY`, `END`, `KEEP` (5 ranges) | SHARC addresses in PNO, no `A` lines | fixed, guard `ROWS`=957, `WORDS`=802; the error text says "OS v1.60 to v1.66" (stale for v1.68, the test passes) | works |
| `fx/fw_leslie*.rs` (572 lines of `fw_leslie_data_*`) | PNO windows and ARM words, embedded | fixed in the source (constants of v1.66 boot); no file read at run time | valid for v1.68 (s1, s2) |
| class C tables (`fw_coeffs`, `fw_*_tables`, `synth/fw_*_tables`, `zone_table`, ...; `tools/fw-derived-baseline.txt`) | embedded copies | fixed (values) | 2 tables checked byte for byte (s1); others not traced to the boot traffic, so not established |
| `nord-lle/src/sound_bind.rs` | `FILE_READ 0xC0094EA0`, `DIR_LOOKUP 0xC0096264`, `LOADER 0xC00C0444`, `SELECT 0xC00AAA58`, `GPIO_POLL_PC 0xC006CD60`, `STATUS_POLL_PC 0xC00B658C`, `MANAGER_VTABLE 0xC02B06D0` | **fixed, no guard** | **break silently**: equivalents are `0xC0094EF4`, `0xC00962B8`, `0xC00C0498`, `0xC00AAAAC`, `0xC006CDAC`, `0xC00B65E0`, `0xC02B0A38` (all unique windows, support 8 to 64 words, `fw_addr_map.py`) |
| `nord-lle/tests/sy_flash_*.rs`, `sy_flash_common` | `0xC0096264`, `0xC006CD60` hooks | fixed (tests) | same as above |
| `nord-arm/src/machine/hooks.rs`, `poll.rs` | addresses only in comments and `reason` strings; `ALLOW` is keyed by device register words (`0x01C32010`, `0x01D0401C`, ...) | device addresses, not firmware | agnostic |
| `nord-tools/.../arm_sb_bench/report.rs:101` | `0xC00A0248` as report sample | test data | harmless |
| `tools/arm_emu.py`, `arm_boot.py`, `arm_boot_full.py`, `arm_steady.py`, `arm_panel.py`, `arm_dsp_return.py` | the 27 boot addresses | sig through `arm_layout.bind` | work (os-1-68-vs-1-66, arm-layout-discovery s4) |
| `tools/arm_bulk_tables.py` | `BULK_SENDER`, `DSP_DOWNLOAD`, `SPI_DOWNLOAD_BLOCK`, `SPI_TRANSFER`, `FILE_READ`, port window | **fixed** (DSP_DOWNLOAD and two more are in `Layout`, but the script keeps its own copies) | **crashes** on v1.68 (s2) |
| the other probe scripts: 122 files in `tools/` hold `0xC0xxxxxx` literals, 828 lines in all | probe addresses of single experiments | fixed | v1.66 only; port on demand (`fw_addr_map.py`) |

Counts: `grep -l -E "0xC0[0-9A-Fa-f]{6}" tools/*.py` gives 122 files, 828 lines; `ls tools/arm_*.py` 94 files; Rust outside `nord-arm/src/machine/layout/` has only the `sound_bind.rs` and test addresses above plus comments.

Two guard problems found:

1. **`nord-lle` sound bind has no guard.** On v1.68 the hooks are installed on addresses that hold other code: no error, the sound library bind just does not work. Not run on v1.68 here, so the failure mode is predicted from the address map, not observed.
2. **Stale text.** `AGENTS.md` said the ARM harness is v1.66 only (fixed in this PR); the Farfisa guard message says "OS v1.60 to v1.66".

Also: the 572 lines of `fw_leslie_data_a/b/c.rs` (DM windows of the boot state, "derived words") are not in `tools/fw-derived-baseline.txt` and `python tools/check_fw_derived.py` passes (35 paths). Whether they are class B or D is the owner's call (D128); it is recorded here because the ratchet does not see them. No file was added to the baseline.

## 5. Design: version agnostic loading

Principle: a stage is **located** in the user's file by content, **checked** by a fingerprint of what it extracted, and **refused** with a message that names the stage, the OS version and the supported set. No silent fallback to v1.66.

| Layer | Today | Proposal |
|---|---|---|
| ARM code addresses | `Layout::resolve` (anchors) | Done. Move the remaining users (`nord-lle` sound bind, `arm_bulk_tables.py`, hooks in tests) onto it: add the seven `sound_bind` addresses and the bulk sender / file read to `anchors.txt` (the generator `arm-layout anchors` takes the two images). `Layout` carries them, the bind reads `machine.layout.file_read` |
| DSP images | chain scan, no offsets | Done. Keep. All stages use `image_of(code, PNO)` only |
| SHARC routine and DM ranges (`GEN`, `PROC`, `KEEP`, `ENTRY`) | fixed SHARC addresses, row and word counts, fnv guard | Keep the constants (the SHARC image is a different artifact from the container and has not moved since v1.60), but guard by **image fingerprint of the PNO image** first: `fnv1a64(PNO)` in a small `SUPPORTED_PNO` list. A new PNO image then says "unsupported PNO image `<fnv>` (known: v1.60 to v1.68)" before any row decoding |
| Bass `A` ranges (ARM rodata) | per version shift table, picked by output fnv | Replace the table by **content hashes**: for each of the 53 ranges store `(dm_addr, count, fnv of the 4 x count bytes)` instead of `offset`. At load, one pass hashes every **byte offset** (not only 4-byte aligned positions: `A,955b6,b8,444187` sits at `0x444187` in v1.66 and `0x444527` in v1.68, both unaligned; use rolling hashes as `layout/scan.rs` does) and finds each range. This is a derived value (D20, as the anchors are), works for any shift, and a range that vanished is reported by dm address. Keep `OS_V168` as cross-check until two more versions agree |
| Leslie and class C | embedded v1.66 values | Add a boot traffic gate instead of a loader (it covers only the words the capture observes, not every embedded class C table): `tools/arm_bulk_tables.py capture` on the user's file must give the same **final DSP state** (last write per DM word) and the same order for order-sensitive words as the fingerprint stored in `docs/research/data` (a multiset alone accepts `(W,1),(W,2)` against `(W,2),(W,1)`), else print "this OS differs from the embedded Leslie words". Optional, off by default |
| Failure mode | per stage strings, one says "v1.66" | One type `FwSupport { stage, os_version (container `+0x21`), image_fnv, supported: &[u32] }` with `Display`: "Bass stage: OS v1.70 (`image fnv`) is not supported; verified: v1.66, v1.68". `os_version` comes from `firmware::os_version` (exists) |
| Tests | one env var `NS4_WAVE_TABLES`, one file | `NS4_OS_UPDATES` = a directory (or `NS4_OS_UPDATE_166`, `_168`); a helper `for_each_update(\|ver, path\| ...)` runs the real file tests per version and returns early, printing `skipped: no file`, when none is set. Synthetic images keep the unit coverage (D128). Add the fnv of each supported container to a table so a wrong file fails the test rather than being skipped |

### Ranked follow-up PRs

| # | PR | Size | Why this rank |
|---|---|---|---|
| 1 | `nord-lle` sound bind on `Layout`: 7 addresses into `anchors.txt` / `Layout`, bind guard that fails with the field name, tests on synthetic and on both real images | S to M (about 250 lines) | The only Rust path found that breaks silently on v1.68 |
| 2 | `tools/arm_bulk_tables.py` on `arm_layout.bind` (5 literals), plus a Python test that the two images give equal final DSP state per DM word and equal order in the `boot` phase (skips without files) | S (about 100 lines) | The boot log capture is the source of `nord-lle` boot logs; it crashes on v1.68 |
| 3 | `FwSupport` error type and one guard message for Bass, Farfisa, Leslie (no code edits to the stages beyond the error construction; wait for `bass-native` and #868 to merge) | S | Clear failure text, removes "v1.60 to v1.66" |
| 4 | Per version real file test matrix (`NS4_OS_UPDATES`), container fnv table, fix `render_opts` env dependent test | S | Makes "works on 1.66 and 1.68" a CI-able statement for anyone holding the files |
| 5 | Bass `A` ranges by content hash instead of `OS_V168` | M (about 300 lines, after `bass-native` lands) | Removes the last per version table in `nord-core`; only needed once a third version exists |
| 6 | Boot traffic gate for Leslie and class C words (s5 table) | S | Detects a future ARM change the DSP images cannot show |
| 7 | Port probe scripts to `arm_layout.bind` as needed | L, on demand | One experiment each; no product path |

No decision row is proposed: items 1 to 4 apply D128 and D267 as they stand; item 5 would change how `A` lines are stored (a new D number, to be taken from `main` when it is made).

## 6. What could not be verified

- No v1.68 hardware, no v1.68 `.ns4p` or `.ns4b`: key, program load and edit traffic of v1.68 is not compared (EEPROM erased in the boot runs). The traffic equality in s2 is boot and settle only.
- The `nord-lle` sound bind on v1.68 was not run; the breakage is predicted from the address map. The mapped v1.68 addresses are `fw_addr_map.py` outputs with unique windows, not checked with a disassembler.
- Audio of the Bass, Farfisa and Leslie stages on v1.68 was not rendered or compared; the real file tests only prove that the image builds and that fingerprints equal.
- `bank0_SRAM` (100 bytes) and `bank0_ARM0` (3 bytes) differences between the versions are still unexplained.
- Older updates (v1.44 to v1.64) were compared by DSP image hashes only; the Bass and Farfisa stages were not run on them, and v1.60 to v1.64 have a different FX image.
- Only two class C tables were checked byte for byte in the v1.68 rodata; the other class C tables were not traced to the captured traffic, so v1.68 validity is not established for them (s2).
- The scratch copy of `arm_bulk_tables.py` and the logs are local (`C:/tmp`), not committed (the logs hold DSP message words, D20/D128).

## Implications

- For the inputs compared here, v1.66 and v1.68 agree: the five DSP images (so the Bass, Farfisa and Leslie routines) and the ARM to DSP boot and settle traffic are identical. Program, key and edit traffic is not compared, and the `bank0_SRAM` and `bank0_ARM0` differences are unexplained, so this is not shown for every input. The ARM code and the rodata sit at other places.
- The remaining version dependence is in three places: the Bass `A` offsets (a two entry table), the `nord-lle` sound bind addresses and the Python harness literals. Only the sound bind fails without a message.
- A fixed delta per version does not generalise (`+0x368`, `+0x398`, `+0x3A0` inside one image); content hashes or anchors do.

## Follow-ups

- The seven PRs of s5, in that order. PRs 3 and 5 wait for the `bass-native` session and PR #868 (they touch `b3_bass_fw` and `farfisa_fw`).
- Owner call: class of `fx/fw_leslie_data_*.rs` (B or D) and whether `check_fw_derived.py` should see them.
- Capture a v1.68 `.ns4p` / `.ns4b` and a program-store boot to compare key, program and edit traffic (open from os-1-68-vs-1-66 s8).
