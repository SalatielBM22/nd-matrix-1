# FFS mount: a run-time image the ARM mounts, SY and SMP (2026-12-07)

- **Checked:** 2026-12-07, OS v1.66, local images in `C:/tmp/lledir3` (`NS4_LLE_DIR`), base `main` at PR 869.
- **Sources (local, never committed):** `bank0_CODE.bin`, `bank0_SRAM.bin`, `eeprom-sample.bin`; SMP DSP image `target/DSP/dsp_image_4_SMP.bin` listed with `sharc-disasm`; Rust ARM boot with a `FlashDevice` behind chips 3 and 4. Earlier work: [golden-audio](golden-audio.md) s21, s23, [sy-pitch-ffs-route](sy-pitch-ffs-route.md) (PRs 862, 864, 867). Code: `crates/nord-lle/src/ffs_image.rs`, `crates/nord-arm/src/machine/flash_service.rs`, tests `crates/nord-lle/tests/ffs_mount_smp.rs`, `ffs_mount_sy.rs`.
- **Question:** decode the FFS on-flash format from the ARM code, build a mountable image at run time from synthetic content, mount it and report how far the chain (file listed, library list, load/select, (page, position) pairs, first SMP output) gets.

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. The format (SY and SMP share one block layer, two geometries)

| Item | SY | SMP | Tag |
|---|---|---|---|
| Device object (`[dev + 0x10]` block bytes, `+0x14` data bytes) | `0x10000`, `0xFF80` | `0x20000`, `0x1FF00` | VERIFIED (boot dump; `find_devices` signature scan finds both SMP devices) |
| Scan stride (flash halfwords per block) | `0x8000` | `0x10000` | VERIFIED (s21, test) |
| Header halfwords before data | `0x40` | `0x80` | VERIFIED (data at halfword `0x80` read back by the length word, test `ffs_mount_smp`) |
| Block header | halfword 0 `h0` = file id, halfword 1 `h1` = sequence, byte swapped in the array (`id << 8`) | same | VERIFIED (`sy_flash_mount.rs`, `ffs_mount_smp.rs`) |
| Blocks of one file | keys `(id, 0..n-1)`, first block `h1 = 0`; the ARM sorts by `h0 << 16 or h1` | same | VERIFIED |
| Stream | length (u32 LE), two zero words, file bytes; big endian halfwords from the data start of each block; group size `(len + 7 + 4 + data) / data` must equal the block count | same | VERIFIED |
| Directory | none separate: the file lookup `0xC0096264` is a lower-bound search over the sorted block records (`[dir + 0x2C]` vector, `[dir + 0x10 .. + 0x14]` range) comparing `h0`; `[dir + 0x14]` counts live files' blocks | same | VERIFIED (listing `0xC00507A4`, tests) |
| Checksum layer `0xC0097B04` | a plain **byte sum** over sector reads, not a CRC; the file's check never compares a stored sum in the mount path (a zero or modelled job result is accepted) | same | VERIFIED (listing; mount passes with the job unmodelled) |
| Sound library volumes | the sample manager (`0xC055D9B0`) sits on the SY device | volume 0 and volume 1 managers (vtable `0xC02B06D0`) sit on the 8080 and the 112 block SMP devices | VERIFIED (object dump: manager `+8` = device) |
| File to (page, position) | SY page `k` = the `k`-th block by key, `DM(0xB2000 + k) = block * 0x4000` (the ARM uploads it); SMP directory `DM(0xB237B + k) = 0x80 + k * 0x10000` | | VERIFIED (s21, s23, `sy_real_flash.rs`) |

## 2. What was missing for the SMP: its own read service and checksum go word

The one block SMP file mounted at once (its header read comes back zero and a zero header is a valid one block file, the same accident as the SY). A two block SMP file was re-classed (`+0x10 = 2`, the program commands `0x25 / 0x29`) because the check reads the group header through the **SMP flash read service**, which `DspReturn` did not serve (only the SY mailbox was modelled).

| Fact | Result | Tag |
|---|---|---|
| ARM request | a read at byte position `p` for 12 bytes sends `DM(0xB637B) = p / 2` and `DM(0xB637C) = 3` (words); no claim word | VERIFIED (test log: position `0xFC` gives `0x7E`, `3`) |
| DSP handler | SMP image offset `0x9BEE`: reads `0xB637B`, `0xB637C`, clears the count first (`DM(0xB637C) = M0`), stages at `R7 = 0x96000`; dispatched by `IF NE CALL 0x1C0F9B` on a non-zero count | VERIFIED (listing) |
| Checksum job | the ARM writes `DM(0x9409F) = 1` (pc `0xC02488C4` path, same code as the SY's `0xB6510`) and polls it; the SMP clears it at `0x9D9C`, list at `DM(0x940A0)`. Without the clear the boot stalls at pc `0xC0248958` | VERIFIED (listing, run) |
| Fix | `flash_service.rs` holds the mailbox per chip (SY, SMP) and `DspReturn` serves and clears accordingly; unit tests in both files | VERIFIED (tests) |
| Result | a two block (0x30000 byte) synthetic SMP file mounts: `[dir + 0x14] = 2`, no re-class, lookup returns 0 with length and block count 2; the read at byte `0x100` returns the length word `0x30000`, at `0x1000` the synthetic bytes | VERIFIED (test `a_two_block_smp_file_mounts_...`) |

The staged halfword order of the SMP service is **ASSUMED** equal to the SY's (high half first); the mount does not depend on it (only the length word is read, and `00030000` came out right), the content order would matter for a piano read.

## 3. How far the chain gets

| Step | SY (synthetic sample, `ffs_mount_sy.rs`) | SMP (synthetic piano file, `ffs_mount_smp.rs`) |
|---|---|---|
| Image built from synthetic bytes | yes (`ffs_image::lay_out`, `synthetic_file`) | yes |
| Boot reaches the main loop with the file | yes | yes |
| File listed (`[dir + 0x14]`, lookup returns 0, descriptor length and block count) | yes | yes |
| Firmware's own use of the file at boot | the boot creates one sample pool object (key = id), no hook | the boot's library code looks up entry 1 on the SMP device three times (callers `0xC0239B78`, `0xC023A0A0`, `0xC00BA294`, the last walks the directory records and parses names) and reads its header three times; the other storage is asked 16 / 18 times either way |
| Sound manager pool / library list non-empty | sample pool: one object | **not shown**: the piano manager list is identical with and without the file (checked on `[mgr + 4]` pool) |
| Load (`0xC00C0444`), select (`0xC00AAA58`), sample loader (`0xC01D710C`) | not called by the boot | **not called** |
| (page, position) pairs `DM(0x9240A..0x9240F)` to SY / SMP | not sent without a trigger | not sent |
| First SMP output | not reached | not reached |

**Not verified / not reached:** the piano library list (OQ49), the select trigger, the pairs and any SMP output. The three firmware callers above are the next lead: `0xC00BA25C..0xC00BA448` walks the directory records, looks each id up, reads the file and parses a name (extension split at `.`), so it probably needs a **file name** in the synthetic header (the device header holds the name at `+0`, 0x20 bytes; `device_image` writes it) and a header type word the walk accepts. Whether the synthetic `CNSP` body is enough, and what the walk stores into the list, was not decoded in this session. Nothing here changes a default.

## 4. Version tolerance

`ffs_image::SIGNATURES` / `locate` / `locate_all` find the lookup, the record search and the re-class by their first four instruction words and fail with a message naming the entry point and `docs/research/ffs-mount.md` when a signature is missing or ambiguous (test `the_ffs_entry_points_are_found_by_their_code_signature`: unique in v1.66 at the addresses used). Devices are found by data signature (`find_devices`: block bytes and data bytes at `+0x10 / +0x14`), no fixed heap address. The SMP mailbox addresses (`0xB637B`, `0x96000`, `0x9409F`) are DSP image addresses and need the same check against the 1.68 SMP image (audit of PR 870).

## Implications

- A mountable file image is now a library function with synthetic content, so mount experiments no longer need a vendor `.nsmp4` or `.npno`.
- The SY needs nothing more; the SMP needed its own mailbox model, now present.
- The library list is the remaining step to the select path, not the block layer.

## Follow-ups

1. Decode `0xC00BA25C..0xC00BA448` (directory walk, name parse, `0xC00B92E4` list add) and the `0xC0239B40` / `0xC023A050` callers; try a header with a name and a plausible type word, then look for the piano list `[view + 0x34]` and a PIANO SELECT turn (golden-audio s25).
2. Check the SMP mailbox addresses and the staged halfword order against v1.68 and a real read (OQ49, OQ22).
3. Second SMP region (112 blocks, flash base `0x3F200000`): lay out and test the volume 1 manager.
