# SY pitch entry `e`, ninth hunt: the FFS route and the file lookup (negative, 2026-12-06)

- **Checked:** 2026-12-06
- **Sources (local, never committed):** OS v1.66 `bank0_CODE.bin` / `bank0_SRAM.bin` and `eeprom-sample.bin` in `NS4_LLE_DIR`, the Rust ARM boot with a `FlashDevice` behind chips 3 and 4 ([golden-audio](golden-audio.md) s21, s23), ARM listings `0xC0096264`, `0xC00507A4`, `0xC0051094`, `0xC0050688`. New test `crates/nord-lle/tests/sy_flash_mount.rs`. Background: [sy-pitch-entry-writer](sy-pitch-entry-writer.md), [dsp-to-arm-return](dsp-to-arm-return.md), D65, D147, D153, D176, D196, D219, D224.
- **Question:** The task from the audio-remaining row 2: can the FFS (a mountable image, the library list) or the SMP gate trigger produce the writer of the SY sample pitch entry `e`, without repeating the eight earlier hunts?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. Short answer

| Question | Result | Tag |
|---|---|---|
| Writer of `e` found? | **No.** Nothing new reaches `DM(0x9354A + k)`. No default, golden or `render_hash` changes; `with_pitch_entry` stays | VERIFIED (negative) |
| What is the "directory" `[device + 0x60]` of the file lookup `0xC0096264`? | **The block table object itself, not a separate file system.** The lookup calls `0xC00507A4(out, dir, id)`, a lower-bound binary search over the sorted record pointers `[[dir + 0x2C]]` comparing the halfword at record `+4`, inside the range `[dir + 0x10] .. + [dir + 0x14]`; "not found" (return 6) is `index == [dir + 0x10] + [dir + 0x14]`. The sample bind stand-in (`sample_bind.rs`) writes exactly these two fields and one record | VERIFIED (listing `0xC0096270..0xC00962A4`, `0xC00507A4..0xC0050838`) |
| Record layout (0x10 bytes) | `+0` u16 block index, `+2` second header halfword (`h1`), `+4` first header halfword (`h0`) the lookup compares, `+6` copy of `h0`, `+8` flag 1, `+0xC` sort key. Counters of the scan `0xC0051338..0xC0051380`: `[dir + 0x10]` counts `[rec + 4] == 0`, `[dir + 0x18]` counts `[rec + 4] == 0xFFFF`, `[dir + 0x14]` the rest | VERIFIED (listing; object dump) |
| Byte order of the header halfwords | **Swapped.** A flash word `5` reads as `0x0500` in the record, so a header `h0 = 5` is written as `0x0500` into the modelled array. The `FlashDevice` stores no swap (the SPI answer is big endian, the ARM loads it little endian) | VERIFIED (run: `+6 = 0x0500` for array word 5, `+6 = 5` for array word `0x0500`) |
| Does a run of blocks keyed `(id, k)` give a findable file? | **Not without a file header; with one, yes (one block).** First block `h1 = 0` (the check compares `h1` with a counter that starts at 1), then a 12 byte file header read from flash halfwords `0x40..` (the first buffer halfword reads 0): word 0 a length with block count `(length + 7 + 4 + 0xFF80) / 0xFF80` equal to the group size, word 1 not `0xFFFFFFFF` (`-1` = unfinished file, re-classed). A one block file with a zero header is not re-classed and `0xC0096264(dev, 5, out)` returns 0 with `out[0] = 5 << 16` (test `a_block_with_h1_zero_and_a_zero_file_header_passes_the_check_and_the_lookup_serves_it`). A two block file (length `0x10000`) boots into a DSP status poll at pc `0xC0248980` (reads of `DM(0x9409F .. 0xB6510)`, 1,000 captured, none answered), the next layer. **Without that header:** After the boot the records of three live blocks read `+4 == 0`: the scan stores `h0 = 5` (pc `0xC00512D8`), then the flash check `0xC0096500` calls the re-class function `0xC0050524` once (lr `0xC0096D84`, argument the block table object, new class 0, count 3), which sets `+2 = +4 = 0`, `+6 = h0`, `+0xC = h0` in the records and programs the headers with the buffered program commands `0x25` / `0x29` (3 each, the boot of an erased flash sends none), the three blocks count in `[dir + 0x10]`, and `0xC0096264(dev, 5, out)` returns 6 | VERIFIED (test `live_blocks_are_scanned_with_the_header_halfwords_byte_swapped_and_the_lookup_still_misses`) |
| SMP gate trigger / select | **Not run.** [golden-audio](golden-audio.md) s24 and s25 show that the select is reached only from a decoded record (type 12 event) or a library list, and neither exists without a mountable library; this hunt did not get that far | OPEN |
| What is left for `e` | the same list as D224, now with the first half of the FFS decoded: (1) why the check `0xC0096500` re-classes the blocks: its group loop starts at pc `0xC0096794`, reads a 12 byte file header per group (word 0 a length, the block count is `(length + 7 + 4 + 0xFF80) / 0xFF80`, word 1 `0xFFFFFFFF` marks an unfinished file, group counter compared at `0xC0096D5C`), but the flash model sees **no read of block data** in the run (only the header scan and the program polls), so where that header comes from is unknown; `FlashDevice` also ignores the buffered program commands, a gap to close; (2) the file entries are not a separate layer: the lookup reads the block table records (file id = `h0`, sequence = `h1`), the check `0xC0096500` validates the 12 byte header; (3) only then the (page, position) pairs of a real file and the SY read of real page headers | OPEN |

## 2. Why this does not move `e`

The ARM never writes the window (D219 static census: 313 call sites, none addresses `0x93500..0x935A0`), and the flash and DMA paths the SY owns write only `DM(0x935D3)` and the staging ring (D141, D176, D196). A mountable image would give the ARM real (page, position) pairs and the SY real page headers, which closes the 21 word gap of [golden-audio](golden-audio.md) s20, but no step of that path stores into the window; the hypothesis that `e` rides in a page header word is not excluded and not shown (the real stream decode of D112 has no pitch word). So the image work is worth finishing for its own sake, and `e` stays the stand-in until a run with real pages shows a store or a read of the window.

## 3. Follow-ups

1. Done (s1): the move is the re-class `0xC0050524` called by the check `0xC0096500`; a one block file passes it and the lookup serves it. Open: the length granularity (word 0 low half read 0 whatever halfword `0x3F` held, so lengths come in 64 KiB steps in this layout: check the sector reader `0xC0097A70` / `0xC004AFA8` offset), the multi block file and the DSP status poll after it (pc `0xC0248980`, which DSP words the ARM waits on). Model the buffered program `0x25` / `0x29` in `FlashDevice` so the ARM's own writes reach the array.
2. Find the builder of the library file entries above the block table (the callers of `0xC0096264` and `0xC0094EA0`) and what it needs from the first data block.
3. With a file found, run the sample loader `0xC01D710C` without library hooks and compare the pairs with the stand-in (`DM(0x9240A..0x9240F)`); then the SY read of real pages with the `epchain` model and a flash image behind it.
4. The SMP gate trigger (a type 12 record) stays blocked on the library list.

## Reproduce

```bash
export NS4_LLE_DIR=<dir with arm/bank0_CODE.bin, bank0_SRAM.bin, eeprom-sample.bin>
cargo test --release -p nord-lle --test sy_flash_mount
```

## Status poll after a two-block mount (follow-up 1)

Checked 2026-12-06. A file with two blocks makes the ARM use the DSP flash read service
(`DM(0xB6000)` address, `DM(0xB6001)` go, claim `DM(0x93DF6)`) and then start a DSP checksum
job: `DM(0xB6510) = 1` (ARM pc `0xC02488C4`), polled at pc `0xC0248980`. The SY idle loop
(`0x1C0869..0x1C08CF`) runs the job at `0x1C09A9` and clears the word at `0x1C09BF`. `DspReturn`
now clears it at once behind an attached flash, so the boot no longer hangs at its budget.
Test: `a_two_block_file_boots_once_the_checksum_go_word_is_answered_and_the_lookup_serves_it`
(`crates/nord-lle/tests/sy_flash_mount.rs`): lookup returns 0, descriptor word 1 = `0x10000`,
word 4 = 2.

Not modelled: the job's result words (`DM(0xB6512..0xB661C)`), buffered program commands
0x25/0x29, and the flash window width: each flash halfword reaches the ARM as a 4-byte slot
(`00 00 hh ll`), which the sector unpack loop at `0xC004B1A0` expects differently. The `e` writer
is still unfound; `with_pitch_entry` stays.

## A real `.nsmp4` as flash blocks (follow-up 2)

Checked 2026-12-07. Test: `crates/nord-lle/tests/sy_sample_flash.rs` (needs `arm/sample.nsmp4`,
local only).

| Finding | Evidence |
|---|---|
| The read service stages **two flash halfwords per DM word**, the first in the high half | the DSP advances the flash address by 2 per word (`0x1C093B..0x1C093E`) and the ARM unpack loop `0xC004B1A0` stores each word as 4 bytes, most significant first; before the fix every halfword arrived as `00 00 hh ll` (EMPIRICAL: the halfword order inside a word is not told apart yet) |
| File bytes are the block bytes after an 0x80 byte header and a 12 byte stream header (`length`, two words), read little endian as words | `0xC0094EA0` maps file offset `o` to `(o + 8 + 4)` into `0xFF80` byte data blocks (`0xC0094F04`) |
| A 17 block `.nsmp4` (key `(1, 0..16)`, length 1,098,488) boots, the firmware lookup returns 0 with length in word 1 and 17 in word 4, and **the boot itself creates the pool object (key 1) in the sample manager, no hook** | `a_laid_out_sample_is_mounted_by_the_boot_and_known_to_the_sample_manager` |
| The sample loader `0xC01D710C` then returns 0xA at `0xC01D71C0` (key already in the pool) | same test; a loader run after the boot does not exercise the file read |
| The boot reads the whole file in 64 word service reads (the checksum job path) | service log (`served`) |
| A plain `0xC0094EA0` call outside the loader does not claim the bus (`[[dev+0x58]] == 0`), so the DSP read service (gated by `DM(0x93DF6)`) is not served and the staging ring keeps the last words | trace of a direct call; the loader's own call path sets the claim |

Recall against that flash (`the_flash_route_sends_the_sy_the_same_voice_words_as_the_library_stand_in`):
the slot binder `0xC01E5978(slot list, 1)` takes the pool object the boot made (no hook), note 60
then sends the SY **the same 17 DM writes as the stand-in run**, among them the pitch pairs
`DM(0x9240A..0x9240F)` = `0xC, 0x2C60, 0xD, 0xB40, 0xD, 0xBE0`. So the stand-in's values equal what
the firmware computes from the real file (VERIFIED, one sample, note 60). Neither run writes
`DM(0x9354A + index)`: the ARM sends no message to the `e` window on this route either, so the
writer of `e` is still unfound (tenth negative result for the ARM side); `with_pitch_entry` stays.
Next: the SY side (does the SY DMA the sample header from the flash pages the ARM mounted into
`e`?), which needs the SY DSP model to read real flash pages.

## The SY on the flash the ARM mounted (follow-up 3)

Checked 2026-12-07. Tests: `crates/nord-lle/tests/sy_real_flash.rs`. New model hook:
`BusNode::load_ext` (SY node: words into the external-port memory, page table left to the ARM).

| Finding | Evidence |
|---|---|
| Packing two halfwords per word, high first, puts the 8026 words of `stream_words(sample, 60, 100)` at logical word `CHAIN_STREAM_START + 7` of the laid out file with 7 zero words before: the ARM's start word (page 12, position `0x2C60`) needs no shift | `the_flash_pages_hold_the_stand_ins_stream_word_for_word_at_the_arms_start_word` (VERIFIED, replaces the EMPIRICAL order of follow-up 2) |
| The ARM's own table upload is `DM(0xB2000 + p) = (3 + p) * 0x4000` for the 17 blocks laid out from block 3, so the sorted block table maps file page `p` to its block | test 3 |
| SY with the flash pages as bank 3 memory and the golden stand-in ARM plays as before (no error, output peak > 0) | test 2 (control) |
| SY on real flash + real ARM (booted against the flash, pool object bound, no `with_pitch_entry`), 2500 ticks, note 60: **no store changes `DM(0x93500..0x935EA)` (the only stores are four zeros over zeros at `0x935E2..0x935E5`, pc `0x1C0C8D`, the chain builder's TCB loop); the 160 words of `e` end as they began; step word 0; the voice output is silent** | test 3 |

Harness lessons (each cost a wrong first result): `Core::enable_epchain` starts a fresh model, so a
second call wipes the external memory loaded before (`load_ext` enables it once); the SY model has no
flash on its bus, so the ARM's flash traffic to it (claim `DM(0x93DF6)`, read service `DM(0xB6000/1)`,
checksum words `DM(0xB650F..0xB661F)`, descriptor words `DM(0..0xFF)`, bank 1/2 stores) is dropped from
its message stream, otherwise the SY runs its own read service and spins at `0x1C087F`; mapped words
past the stroke's last word (real file data) make the unpacker spin at `0x1C12DD` in earlier runs
that loaded one page at a time, which is not seen once every page is loaded.

Scope of the negative: it holds for this filtered 2500-tick playback run only. `block_words` leaves
out each physical page header (the first `0x20` words of a page), and the ARM's flash-service and
checksum messages to the SY are dropped (`NoFlashTraffic`), so a writer that needs those paths was
not exercised; they are untested, not excluded.

Verdict: **eleventh negative result** for the modelled playback path: with the real file, real page
table and real ARM the SY gets no `e` from anyone and plays nothing without the stand-in entry. Still
open: a writer on the unmodelled paths above, the SMP gate trigger (OQ22), or the stand-in being the
real thing (an `e` computed by the SY from data the ARM sends that the harness does not model).
