# LLE flash reads: the `.ns4b` library served as sample flash (2026-12-21)

- **Checked:** 2026-12-21, OS v1.66 (`Update Nord Stage 4 OS v1.66.exe`, container `0x79CB30`, 4,037,080 B, `ns4 inspect --verify` all six checksums OK), factory bank `Nord Stage 4 Factory Restore RevK v1.66.ns4b` (3,143,490,731 B, 1,171 entries: 384 `.ns4p`, 195 `.nsmp4`, 38 `.npno`), program "Acoustic Guitar" stored as the boot program (`tools/make_program_eeprom.py`). Base: PR branch on `main` of 2026-12-21.
- **Sources (local, never committed, D20 / D128):** `.reference/` bank and OS zip, `target/fw_unpacked/bank0_*.bin`, `target/lledir/arm/` (`NS4_LLE_DIR`). Code: `crates/nord-arm/src/machine/flash_backing.rs`, `crates/nord-lle/src/library_flash.rs`, `crates/nord-lle/tests/library_flash_boot.rs`. Background: [ffs-mount](ffs-mount.md), [sy-flash-bus-hunt](sy-flash-bus-hunt.md) (D176), [sy-flash-service-hunt](sy-flash-service-hunt.md) (D196), [audio-remaining](audio-remaining.md) row 2, [dsp-to-arm-return](dsp-to-arm-return.md).
- **Question:** the ARM's sector reads of the sample flash returned zeros (erased words). What changes when they are served from the user's `.ns4b`? Does the ARM then send the message that fills the SY pitch entry `e` (`DM(0x9354A..)`) or the step word `DM(0x9242D)`? Do sample maps and stroke tables reach the DSP?

Tags follow `.agents/rules/provenance-in-code.md`. Only counts, addresses and pcs are quoted; no library or firmware byte.

## 1. The backend

`NS4_LLE_FLASH_IMAGE=<path to .ns4b>` (default unset: nothing changes, digests unchanged; the path is added to the golden fingerprint only when set). `FlashDevice::backing` is an optional read-only `FlashBacking`; a word the sparse array does not hold comes from it, then reads as erased. `LibraryFlash` lays the archive's files out as FFS blocks ([ffs-mount](ffs-mount.md) s1) without copying them: the `.ns4b` is `ZIP_STORED`, so each file is a byte range of the archive and a flash word is a positional read behind one 64 KiB chunk cache.

| Item | Value | Tag |
|---|---|---|
| `.npno` to SMP (chip 4, 8080 blocks of `0x20000` B), `.nsmp4` to SY (chip 3, 8192 blocks of `0xFF80` B), archive order, id from 1 | placement and ids are a placeholder; the real allocator is unknown | ASSUMED |
| Stream: length word, two zero words, synthetic device header, file from `CNSP` / `NSMP` | same builders as the loaders' stand-ins | EMPIRICAL (the firmware accepts it, section 2) |
| Read-only, bounds checked: a word outside any file or in a header gap reads erased `0xFFFF`; a truncated archive range reads as erased | tests `library_flash::tests::*` | VERIFIED (unit tests on synthetic archives) |
| The served words equal `ffs_image::lay_out` of the same bytes | `a_piano_reads_back_through_the_same_words_as_a_laid_out_array`, `a_sample_goes_to_the_sy_chip_with_its_own_header` | VERIFIED |

The factory bank holds 2,107 MB of pianos and 1,036 MB of samples; the tables hold about 1.06 GB (SMP) and 0.54 GB (SY). Laid out: **SMP 28 of 38 pianos (8,039 blocks), SY 103 of 195 samples (8,189 blocks), 102 files skipped** (VERIFIED, run below).

## 2. Run: zeros against the library

**Run record.** One run each, 2026-12-21, cloud container (Linux 6.18, x86_64), `cargo +1.100.0 test --release`, tree at commit `04ec4c2` (this note's numbers; later commits only harden the backend and change no counter), OS v1.66 images from `ns4 inspect --unpack`, bank and EEPROM as in the header. `target/lledir/arm/eeprom-sample.bin` was built by `uv run --with unicorn --with capstone python tools/arm_screens.py boot ... --out target/oled/state.bin`, `tools/arm_store.py store ... --out target/oled/eeprom.bin`, then `uv run python tools/make_program_eeprom.py target/oled/eeprom.bin "Program/Bank A/Acoustic Guitar.ns4p" target/lledir/arm/eeprom-sample.bin` (the `.ns4p` extracted from the bank into `target/prog/`). The tag VERIFIED below means "measured in that run"; This is a single-run measurement on 2026-12-21, tree `04ec4c2`; repeating it needs the factory bank and OS v1.66 files that CI and reviewers do not have (the commands above are the re-run). The counters are deterministic for a fixed image set (the boot is single threaded), but no second run was made.

Command (release, `CARGO_TARGET_DIR=target/ci1100`, boot to the main loop `0xC00A0248`, then ticks):

```bash
NS4_LLE_DIR=$PWD/target/lledir NS4_FLASH_TICKS=4000 \
  cargo +1.100.0 test --release -p nord-lle --test library_flash_boot -- --nocapture            # zeros
NS4_LLE_FLASH_IMAGE="$PWD/.reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b" NS4_LLE_DIR=$PWD/target/lledir \
  NS4_FLASH_TICKS=4000 cargo +1.100.0 test --release -p nord-lle --test library_flash_boot -- --nocapture   # library
```

| Counter (boot to main loop) | zeros | library | Tag |
|---|---|---|---|
| ARM instructions to the main loop | 407,825,677 | 6,122,825,677 | VERIFIED (run) |
| directory lookups `0xC0096264` / file reads `0xC0094EA0` | 16 / 18 | 577 / 6,001 | VERIFIED |
| sample loader `0xC01D710C` calls | 0 | **103** (one per laid out `.nsmp4`) | VERIFIED |
| piano loader `0xC00C0444`, select `0xC00AAA58` | 0, 0 | 0, 0 | VERIFIED |
| words served by the read service, checksum jobs | 0, 0 | 353,685, 2 | VERIFIED |
| SY stores `DM(0xB6000/1)` (read service mailbox, pcs `0xC004B060`, `0xC004B0B4`) | 0 | 6,590 each | VERIFIED |
| page table `DM(0xB2000..)` stores (pc `0xC01D0DA8`) | uploaded in both | uploaded in both | VERIFIED |
| flash init failure `0xC0247F50` | no | no | VERIFIED |

So the boot now **reads the real library**: the sample manager scans every laid out sample file through the file layer, runs its sample loader 103 times, and the ARM stores new chip 3 traffic (pc `0xC004B060` / `0xC004B0B4` mailbox writes, `0xC01D4440` per voice record stores at `0x921A6 + 0x16 k`, value `0x3D4CCCCD`, which are the same record stride the zeros run fills from `0xC0062E44`). Boot cost grows 15x in instructions (34 s wall in release against about 3 s), because the manager reads 6,001 file ranges.

The Sample program is active: `flagged_layers` = `[0]` in both runs (layer A has the sample flag), so the Sample branch is the one the boot configured.

## 3. The pitch entry `e` and the step word

| Probe | Result | Tag |
|---|---|---|
| ARM to SY (chip 3) stores to `DM(0x9354A..0x935EA)` (`e`) and `DM(0x9242D)` (step word), boot plus 4,000 ticks, library served, Sample program active | **0 and 0** (zeros run: 0 and 0) | VERIFIED (run, `e window ... : 0`) |
| Same with a note on (`NS4_FLASH_NOTE=60`) | the ARM **faults at tick 557** in the main loop (`blx` through the object list at `0xC00A035C`, `r0 = 0xC029FEAC`, jump to `0xFFFEE284`, lr `0xC00A0360`); 0 and 0 before the fault. The zeros run survives 6,000 ticks with the note | VERIFIED (run); the cause is not found |
| Computed-address messages after the directory reads | none reaches the SY window `0x93500..0x9359F`; the new SY stores are the mailbox, the voice records and the page table | VERIFIED (histogram of `(pc, address page)` per chip) |

Outcome: **(2) for the boot and the idle main loop, (3) for the note-on branch.** With real directory and file reads and the Sample program loaded there is no ARM-side writer of `e` or of the step word, which is evidence consistent with a DSP-side writer (the SY DMA, D176 / D196), not a proof: it rests on 4,000 ticks, ASSUMED placement and ids, and no completed note-on. The note-on branch is not reached to completion: the library run faults first, so "no writer on a played note" is **not** shown. The fault is a new finding: something the zeros run never builds (a loaded sample object) leaves a listener list entry that the note-on handler calls. A pc watch on `0xC00A0354` at tick 557 would name the object.

## 3a. The note-on fault at tick 557: what the watch shows (2026-12-21)

Probe additions in `crates/nord-lle/tests/library_flash_boot.rs` (test only, opt-in, default off): `NS4_FLASH_WATCH=1` captures r0..r2 and lr at `0xC00A0354` / `0xC00A035C`; `NS4_FLASH_WWATCH=LO-HI` arms the ARM store census (`arm_wwatch`) from the first boot instruction. Command (single run, 2026-12-21, tree `8d11f390`):

```bash
NS4_FLASH_WWATCH=900457e0-90045830 NS4_FLASH_WATCH=1 NS4_FLASH_NOTE=60 NS4_FLASH_TICKS=700 \
  NS4_LLE_FLASH_IMAGE="$PWD/.reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b" NS4_LLE_DIR=$PWD/target/lledir \
  cargo +1.100.0 test --release -p nord-lle --test library_flash_boot -- --nocapture
```

| Fact | Value | Tag |
|---|---|---|
| The loop at `0xC00A034C..0xC00A0384` | `r7` is a list whose word `[r7]` is the entry count; `r8` walks `r7 + 4 ..` and each entry is called as `blx [[entry]]` (`0xC00A0354`, `0xC00A035C`) | VERIFIED (listing `tools/arm_xref.py dis ... 0xC00A02A0 0xC00A03A8`) |
| Listener sequence of the first note-on, zeros run against library run | identical for the first 42 listener calls; the zeros run then ends with `0x9124A78C 0x90F67AD0`, the library run continues with `0x90187470 0x90FF1EC0 0x900452E0` and then values `0x1 0x2 0x3 0x1 0x2 0x0 0x0 0x0 0x4 0x4 0x0 0xC029F654 0x0 0x0 0xC029FEAC` | VERIFIED (run, `listener r0 sequence`) |
| `r7` at the fault | `0x900457E0`, `[r7] = 0xC029FED8` (a ROM pointer, read as the count, so the loop walks past the real entries until it meets a ROM word as an observer) | VERIFIED (run) |
| Who built `0x900457E0` | stores from `0xC0075C3C..0xC0075DB4` (`[+0] = 0xC029FED8` at `0xC0075C50`, `[+4] = 0x900452E0` at `0xC0075C6C`, `0xC029F654` at `0xC0075C70`, `0xC029FEAC` at `0xC0075BE8`): an object constructor, not a list builder | VERIFIED (store census) |
| Table the loop reads | `fp = 0xC055B0F0`, 12 byte entries (init loop `0xC00A02A4..0xC00A0308`), `r4 = 0xC055B108` (entry 2) | VERIFIED (run); which slot holds `0x900457E0` was **not** located (the scan of `fp +- 0x4000` found no word equal to `r7`) |

Cause, as far as the evidence goes: after the library boot the dispatch slot used by the first note-on yields an object built by `0xC0075C3C` (vtable-like first word `0xC029FED8`) where the handler expects a listener list with a count. It is a different object than the zeros run reaches; whether the slot index, the slot content or the object type is wrong is **not** established, and it is **not** shown to be an LLE modelling gap, so no model change was made. Because the note-on never completes, steps "trace the writers of `e` and `DM(0x9242D)` during the note" and "what a native `with_pitch_entry` needs" are **not reached**; the idle-program result of section 3 stands (and stays only consistent with a DSP-side writer).

Follow-ups: (1) a write watch on the table slot (`fp + 12 * idx`, idx from `0xC00A0318..0xC00A0330`) from boot to find who stores `0x900457E0` there; (2) the name of the function containing `0xC0075C3C` (`tools/arm_xref.py`), to see which object kind it builds (a sample voice or a sample layer); (3) rerun section 3 with a note once the slot is explained.

## 4. Do stroke tables and sample maps reach the DSP?

| Item | Result | Tag |
|---|---|---|
| SY sample directory | the sample manager's directory is non-empty (103 files, `sample_loader` returned for each); the DSP receives the page table of the laid out blocks (pc `0xC01D0DA8`, 8,192 stores, same values as the zeros run) | VERIFIED (counts); equality of the values to the real allocation ASSUMED |
| SMP piano stroke tables | the piano loader is **not called** at boot (0 hits), so no stroke table is sent; pianos are listed (28 files) but never selected without a PIANO SELECT | VERIFIED (0 hits) |
| (page, position) pairs `DM(0x9240A..0x9240F)` | none sent in 4,000 ticks | VERIFIED |

## Implications

- Real sector reads work offline and cost only a read-only mapping; the zeros baseline is untouched when the flag is off.
- The ARM does not send `e` or the step word at boot with the served library: evidence consistent with a DSP-side writer. It does not close D196: the placement and ids are ASSUMED, the run is 4,000 ticks and the note-on run faults.
- The first real divergence between zeros and library is the note-on fault. It blocks the question "does a played Sample note make the ARM send `e`".
- The placement is ASSUMED (ids, order, block numbers): a real directory dump of the hardware flash would confirm it, and only the first 28 pianos and 103 samples fit.

## Follow-ups

1. Name the object behind the fault: `NS4_FLASH_NOTE=60 NS4_FLASH_TICKS=6000` run with a watch on `0xC00A0354` (`r0 = 0xC029FEAC`), then decide whether the library layout (ids, header bytes) or a missing model causes it.
2. After the fault is fixed, repeat section 3 with a note on and a PIANO SELECT (stroke tables) and a SAMPLE select.
3. Place the skipped 10 pianos and 92 samples (second SMP region, 112 blocks at `0x3F200000`, [ffs-mount](ffs-mount.md) follow-up 3).
