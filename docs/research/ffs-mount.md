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
| Sound manager pool / library list non-empty | sample pool: one object | **yes once the name ends in `.npno`** (s4); a first check of the wrong structure (`[mgr + 4]`) wrongly showed no change |
| Load (`0xC00C0444`), select (`0xC00AAA58`), sample loader (`0xC01D710C`) | not called by the boot | not called by the boot; select is called after a PIANO SELECT turn (s4) |
| (page, position) pairs `DM(0x9240A..0x9240F)` to SY / SMP | not sent without a trigger | not sent |
| First SMP output | not reached | not reached |

**Not reached in the boot alone:** select and pairs; see s4 for the turn that reaches select.

## 4. The piano library list and the firmware's own select (follow-up, same day)

Tests: `crates/nord-lle/tests/ffs_library_list.rs` (real `Arm0`, `eeprom-piano.bin`, synthetic file).

| Fact | Result | Tag |
|---|---|---|
| The walk | `0xC00BA1F8(list, dev)` runs for both SMP devices at boot: per record `0xC0095C0C` reads the first `[dev + 0x6C] + 0xC` bytes of the file (SMP `0xA4 + 0xC` = the `device_image` header, SY `0x68 + 0xC`), the name is the header string; the list add `0xC00B92E4` runs `strrchr(name, '.')` and compares the extension with `npno` (then `nsp`, `npdl`, `map`, `abc`) | VERIFIED (listing, probes) |
| What makes an entry | the **name must end in `.npno`**; the type word, the `CNSP` marker and the body are not needed for the entry (the add then reads 0x16 body bytes at `[dev + 0x6C] + 0xC`, compares the first word with `CNSP` and picks a kind) | VERIFIED (test; type word variants `onpn`/`npno` made no difference) |
| Result | `[list]` (`0x90705900` in v1.66, found from the call argument) goes 0 to 1; a name without the extension or no file adds nothing | VERIFIED (test) |
| Select trigger | with the entry, a PIANO SELECT turn of **+3** detents (encoder 7, tick 300) calls the firmware's own select `0xC00AAA58` once; -1 or +1 detent and a Program turn do not; without the file +3 does not | VERIFIED (test, probes) |
| Gate | the same turn makes the SMP receive `DM(0x9403E) = 1.0` at tick 422 (four ticks after the scan decoder), which closes the gap of golden-audio s22 (the gates were only ever written 0); the settle writes `0` again at tick 906 (timer expiry) | VERIFIED (run); the later `0` ASSUMED the same settle job |
| Not reached | (corrected in s8: the synthetic body was state 3 "broken", the select returned at `0xC00AAC3C`) load op `0xC00C0444` is not called; no pair `DM(0x9240A..)` reaches the SMP (the synthetic body is not a piano); first SMP output not checked | VERIFIED (test) |

**The body is not the blocker (local oracle, `a_real_npno_header_changes_nothing_...`):** the first 100,000 bytes of a real `.npno` give the same result. The select (`0xC00AAA58(core, 1, 0)`, caller `0xC011FDF8`) walks the manager's pool `[core + 0x14]` and returns at once for a count of 0; only the load op `0xC00C0444` op 1 fills the pool and nothing calls it in 3,000 ticks after the turn. So what is missing is the firmware's trigger of the **load** (a confirm key, a program recall that needs the entry, or a deferred job), not the file. The whole 148 MB file did not mount (no list entry), cause not found (size limit or boot budget).

A MIDI program change (`C0 05`, tick 700, after the turn) makes the select run 3 times instead of once and the SMP get 38 messages instead of about 17, and the load op is still not called (probe, not kept as a test). The load body `0xC00BA99C` has one caller, the op dispatcher `0xC00C0444` itself, which only a virtual call reaches.

Next: find the caller of the load op (virtual dispatch, no direct `BL`; try a key/enter event after the turn and a program recall of a piano program, bean `ns4-veju`).

## 5. Version tolerance

`ffs_image::SIGNATURES` / `locate` / `locate_all` find the lookup, the record search and the re-class by their first four instruction words and fail with a message naming the entry point and `docs/research/ffs-mount.md` when a signature is missing or ambiguous (test `the_ffs_entry_points_are_found_by_their_code_signature`: unique in v1.66 at the addresses used). Devices are found by data signature (`find_devices`: block bytes and data bytes at `+0x10 / +0x14`), no fixed heap address. The SMP mailbox addresses (`0xB637B`, `0x96000`, `0x9409F`) are DSP image addresses and need the same check against the 1.68 SMP image (audit of PR 870).

## 6. Hunt for the load trigger: negative report (2026-12-16, bean ns4-veju)

Local oracle, v1.66, `bank0_CODE.bin` scanned as ARM code from `0xC0000000`.

| Probe | Result | Tag |
|---|---|---|
| Static scan for slot 0 virtual calls (`ldr rx,[ry]; ldr rm,[rx]; blx rm`, adjacent) | 292 sites; all hooked with `CaptureCall`, 2,500 ticks after the +3 turn | VERIFIED (throwaway probe, not kept) |
| Triggers after the turn | MIDI note on 60 (tick 700), note on + off, program change `C0 05`, a panel `Key` (not modelled by `Arm0`, so inert) | VERIFIED |
| Receivers seen at those sites | 100+ vtables, **none** is the manager vtable `0xC02B06D0`; `0xC00C0444` and `0xC00BA99C` never run | VERIFIED |
| Name match | the program stores the piano name "Astoria Grand" in `eeprom-piano.bin`; files named `Astoria Grand.npno` and `Astoria Grand Stw O Lrg.npno` give list 1, select 1, load 0, same as `Synth Piano.npno` | VERIFIED (test `naming_the_file_after_...`) |
| Manager creation | vtable object at `0xC02B06C8` (`0xC02B06D0` is the vptr, slot 0 = `0xC00C0444`); built in `0xC00C0A04` (called once, from `0xC0249C04`), which stores each manager in the library object at `[lib + 0xA8 + 4 i]`, count `[lib + 0xA4]` | VERIFIED (listing) |

Eliminated: a name mismatch, a MIDI note or program change after the select, and every adjacent-pattern slot 0 virtual call site in the image. Open: the caller reads a manager out of `[lib + 0xA8 ..]` and calls slot 0 in a compiler-scheduled sequence the adjacent scan misses, or a deferred job posts it. Next step: a data read watch on `[lib + 0xA8]` (`Hook` is pc-only today), then the readers of that word give the caller. The whole 148 MB `.npno` mount was not retried.

## 7. Follow-up hunt with a load watch (2026-12-16, bean ns4-veju)

New tool: `SysBus::watch_reads(&[(lo, hi)])` (opt-in, `read_trace`, `(address, pc, 0)` census of loads; pages get `HOOK_R`, guest state unchanged, unit test in `sysbus.rs`). Probe results on v1.66 with the local images (throwaway probe):

| Fact | Result | Tag |
|---|---|---|
| Manager objects (vptr `0xC02B06D0`) after the boot | two, `0x90C57CC0` and `0x90C57CD0` in this run; **their first word is never read** (no virtual call on a manager) from the start of the boot to tick 1,500, nor are the two words that hold their pointers (`0x9018C1FC`, `0x901B5AA8`) | VERIFIED (watch set before the boot) |
| Pool the select walks | `[core + 0x14]`, count word first, entries are sound objects with id at `obj + 0x6420` | VERIFIED (listing `0xC00AAA58`, `0xC00BB428`, `0xC0180CD0`, `0xC02445B0`) |
| Who walks the pool at boot | `0xC023FF4C` and `0xC02445B0` read the hub pointer `[x + 0x850]` and walk an empty pool (12 reads) | VERIFIED (watch) |
| Select job | `0xC00BB428` (slot of vtable `0xC02B0750`): decrements `[job + 0x20]`; at 0 it calls `select(core = [job + 0xC], id = [job + 0x18], arg = [job + 0x1C])`; the other select caller `0xC00BB610` is the sibling job `0xC00BB56C` | VERIFIED (listing) |
| Event observers | the class of vtable `0xC02B0750` handles events (type word `[ev + 4]`): `0xC00BB764` counts type 5 (`[obj + 0x28]`) and type `0xB` (`[obj + 0x20 / 0x24]`); methods `0xC00BB504`, `0xC00BB764`, `0xC00BB890`, `0xC00BC690` run 24, 24, 22 and 4 times after the boot, called from `0xC00CCC2C`, `0xC00CCFDC`, `0xC0010814`, `0xC00C75A4` (observer fan-out near `0xC00CCF90`, vtable `+0x1C`) | VERIFIED (capture) |
| Select entry argument | the entry passed is the list index: with four files (ids 1..4) a +3 turn selects entries 1 then 3; load op still not called | VERIFIED (test `the_selected_entry_is_the_list_index_...`) |

So no run reaches the load through a manager virtual call: the managers are built and parked until an event the harness never delivers makes an observer fetch them. Next, in order: (1) log the event types `[ev + 4]` delivered at `0xC00CCFB8 / 0xC00CCFD8` during boot, turn and recall and diff them against the types the observers handle; (2) the readers of the core pointer `0x90CB580C` in the program-recall path (`0xC0121E5C`, `0xC011A9xx`); (3) deliver the missing event by hand once identified (OQ49).

## 8. The select was refused by the slot state, not by an empty pool (2026-12-17, bean ns4-veju)

Local oracle, v1.66. Tests: `crates/nord-lle/tests/ffs_piano_valid.rs` (synthetic file, no vendor bytes), `Hook::CaptureEvent` (probe hook, `hooks.rs`).

**Correction of s4 and s7.** The list `0x90705900` **is** the pool the select walks (`[core + 0x14]`, `0xC00AAA64` reads it, count 1 after the file is listed). The select finds the entry (`0xC00AAAD4`) and then reads the slot state `[slot + 0x64C0]`: any non-zero value returns 5 at once (`0xC00AAAF8` to `0xC00AAC3C`). The state is the file validator's verdict, written by the list add `0xC00B90F8` (`str r7, [slot + 0x64C0]`, `0xC00B9238`): name table `0xC02AE0EC` read by `0xC00B2920`: 0 "Piano is ok", 1 / 4 "Unsupported version", 2 / 3 "Piano is broken", 5 "Piano is too big", 6 "Piano name error". Every synthetic body of s4 to s7 and the first 100,000 bytes of a real `.npno` ended in state 3 ("broken"), so the select returned before it did anything. The conclusion "the load op fills the pool and nothing calls it" was wrong about the pool: the load op is not what gates the select.

| Fact | Result | Tag |
|---|---|---|
| Validator | `0xC00B92E4` (after the extension check) reads 0x16 bytes with `0xC0094EA0(dev, id, [dev + 0x6C] + 0xC, buf, 0x16)`, compares the first word with `CNSP` (literal `0xC00BA1E4`), then the big endian version halfword at buf + 4 (accepted sets `0x423..0x42F`, `0x430`, `0x440`, `0x450`, and `0x464` for this OS, branches `0xC00B9C9C`, `0xC00B9DBC`), then 2 bytes at `[dev + 0x6C] + 0x22` and 2 at `+ 0x628` | VERIFIED (listing, Count-hook visit set) |
| Read shift | with `CNSP` at `DEVICE_HEADER` (0xB0) the word read is the one after `CNSP` (`0xECCD6404` for the real head), so state 3; four zero bytes in front of the body give `CNSP` and a valid state. The cause (read service or the stream head) is not isolated | EMPIRICAL (`ffs_image::SMP_BODY_SHIFT`, test `a_random_body_is_broken_...` against `a_piano_with_the_version_halfwords_...`) |
| Version words | the real head has `0x0464` at body offsets 4, `0x16`, `0x61C` and the real 0x700 byte head is state 0 (head 0x400: state 1 "Unsupported version", head 0x700 and more: 0). A synthetic body with only those three halfwords set (`ffs_image::piano_file`, zeros elsewhere) is state 0; with only offset 4 it is state 1 | VERIFIED (runs; vendor bytes read locally, none committed) |
| Select with state 0 | after the +3 turn the select tail-calls `0xC00A3988(core, 0, slot, arg)` (listing `0xC00AAC38`) once: it loops over 128 zone rows (`0xC00A3A5C`), does four record searches `0xC00507A4` for file id 1 and calls `0xC00B0308` once. **The load op `0xC00C0444` is still not called and not needed to get here** | VERIFIED (test) |
| Note after the select | MIDI note on 60 at tick 700 now makes the SMP receive voice start words at ticks 701 and 702 (29 words after the note tick in the 1,500 tick run, e.g. `DM(0x92856) = 1.0`, `0x92858 = 0x3F7AB576`, `0x9252E = 0x72`); with the broken file, none. First SMP output is not rendered (no audio check in this section) | VERIFIED (test, run) |
| Pairs | no `DM(0x9240A..)` pair reaches the SMP in 1,500 or 3,500 ticks with the synthetic body (sample tables empty), the real 100,000 byte head, or head 8 MB | VERIFIED (run) |
| Whole file | a 40 MB head gives list count 0 (no entry), 8 MB gives one: a limit between 8 and 40 MB (not found; the 148 MB file did not mount in s4 for the same reason) | VERIFIED (probe, not kept) |
| Event observer | the router `0xC00CCE3C` (called from `0xC00C93D4`) hands every event to `[core + 0x5000 + 0x6C8 + 4 i]` slot `+0x1C` at `0xC00CCF90`, `0xC00CCFB8`, `0xC00CCFD8`. Types `[ev + 4]` seen at `0xC00CCFD8` over the boot, the turn and a note: **{2, 3, 4, 5} only** (boot 48 / 70 / 17 / 31, after the boot 17 / 4 / 0 / 0 for 2 / 3 / 4 / 5); `0xC00CCFB8` is never reached; the type `0xB` the observers of vtable `0xC02B0750` count never arrives | VERIFIED (test `the_event_router_delivers_only_...`) |

**What this closes.** The "firmware trigger of the load op" hunt of s6 and s7 chased a call that this path does not need: the firmware's own select + validator are enough to start a piano activation and a note, with a file that passes the validator. No synthetic event is needed, so the opt-in event delivery experiment has nothing to deliver (the event types are logged, nothing is missing at the router). **What stays open:** the pairs. `0xC00A3988` runs over empty sample tables (our body), so the zone rows give nothing to stream; the Python harness path (`sound_bind::bind_library`, load op 1 then select) does produce them with the real file. Whether the load op is the firmware's own way to fill those tables (some other trigger) or a harness artifact is not decided. Next: run the same turn and note with the real tables (a file whose directory the validator and the activation accept at full size, which needs the size limit), and diff the SMP words against the bind path of golden-audio s17.

## Implications

- A piano file that passes the firmware's validator is now a library function (`ffs_image::piano_file`, s8): select, activation and a note's voice start run in the LLE without the harness bind.
- A mountable file image is now a library function with synthetic content, so mount experiments no longer need a vendor `.nsmp4` or `.npno`.
- The SY needs nothing more; the SMP needed its own mailbox model, now present.
- The library list is the remaining step to the select path, not the block layer.

## Follow-ups

1. Done in s4 (walk decoded, list non-empty, select reached by +3 detents). Open: a body the select accepts, the pairs, the held note, and whether the gate `1.0` holds in a golden run.
2. Check the SMP mailbox addresses and the staged halfword order against v1.68 and a real read (OQ49, OQ22).
3. Second SMP region (112 blocks, flash base `0x3F200000`): lay out and test the volume 1 manager.
