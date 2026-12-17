# SY pitch entry `e`, tenth hunt: static census of every SY store (negative, 2026-12-16)

- **Checked:** 2026-12-16
- **Sources (local, never committed):** `target/oracle/sy2.lst` (listing of the SY image `dsp_image_3_SY1SY2.bin`, `adi_dis.py`, `0x1C0300..`); new `tools/sy_store_census.py` (tests `tools/tests/test_sy_store_census.py`). Background: [sy-pitch-entry-writer](sy-pitch-entry-writer.md) s1 to s11, [sy-pitch-writer-static-census](sy-pitch-writer-static-census.md) (D219), [sy-pitch-ffs-route](sy-pitch-ffs-route.md) (D293, follow-ups 1 to 3), D65, D147, D153, D176, D196, D224.
- **Question:** The ARM side was enumerated statically (D219) and the SY side only by literals and run-time watches. Which SY **store sites** can name `DM(0x9354A + k)` at all, when every store (not only the literal ones) is classified by how its address is formed?

Tags follow `.agents/rules/provenance-in-code.md`. Addresses and counts only; no firmware word is quoted.

## 1. What the earlier hunts did (not repeated)

| # | Hunt | Angle | Result |
|---|---|---|---|
| 1 to 2 | s1 to s6 | ARM harness (sample load, bind, note-on, MIDI flow); listing grep of SY / SMP for stores and `FPACK` | no ARM message in the window; only literal into it is the reader `i5 = 0x9354A` (`0x1C0679`) |
| 3 | D111 | init script replay, ring refill model, SY ISR sweep, opcode handlers 1 to 15 with `--watch 0x93500:0xA0` | 0 window writes |
| 4 | D112 | real packed stream, 224 handler fills | 0 writes; stream holds no pitch word |
| 5 | D141, D176 | external-port DMA chains, flash bus, offset table `DM(0xB2000..)` | chains write 0 window words; offset table zero fill |
| 6 | D196 | ARM claimed flash service `DM(0x93DF6)` | lands at `0x93FF7` staging, not the window |
| 7 | D219 | static census of 313 ARM call sites of the path 1 writers | none names the window; SY table senders reach about `0x92E70` |
| 8 | D224 | SY census rerun with the FIFO index bias | same 300 messages, window unchanged |
| 9 | D293 | FFS file lookup, real `.nsmp4` as flash blocks, SY on the flash the ARM mounted | no store changes `DM(0x93500..0x935EA)` (2500 ticks) |

New here: a **whole-image static classification of the SY's own stores**, so that a pointer store that no run drove is still listed.

## 2. Result

`python tools/sy_store_census.py target/oracle/sy2.lst --list`: 820 DM stores in the listing.

| Class | Count | Window? | Tag |
|---|---|---|---|
| Absolute literal `DM(N) = ...` | 213 | **None in the table** `0x9354A..0x9358D`. Four hit the wider window `0x93500..0x935A0`, all pointer words **past the table end**: `DM(0x9358E)` and `DM(0x93590)` (`0x1C059D`, `0x1C05A4`, `0x1C05AB`, `0x1C05B6`) | VERIFIED (tool run, test `test_absolute_store_in_the_window_is_a_hit`) |
| Base register set by a literal in the same run (`i3 = 0x92426` voice records, `i5 = 0x935D4 / 0x935E2` chain builder) | 15 | none resolves into the table; the chain builder stores at `0x935E2..0x935E5` (matches D293: four zeros over zeros) | VERIFIED |
| Base loaded from a fixed `DM(word)` | 2 | sources `DM(0x93DEF)` (SY) and `DM(0x95C6B)`; neither is a window word | VERIFIED |
| Base copied from another register | 17 | per-record offset stores (`dm(off, i3)` after `i1 = i3`), no window address | VERIFIED (classification), ASSUMED (the copied register is a record base) |
| Base not defined in the traced straight run (flow change, loop body, callee) | 573 | not resolved by the linear tracker; 471 go through `i2` (`dm(i2, m2)`), see s3 | open |

The only store family whose address can be **moved by data** is `dm(i2, m2)`, the voice output walk. The census traces its `i2` sources (listing lines, all read):

| `i2` source | Where | Value |
|---|---|---|
| literal | `0x1C0922`, `0x1C0AB3` (`0xB64CB`), `0x1C0A2C` (`0xB6513`) | DMA staging words (checksum / read service buffers), not the window |
| `DM(0x93DEC)` | `0x1C0BAE`, `0x1C0C21`; the only stores are `0x1C0B6C` / `0x1C0B7B` (`r14`, next to `r15 = 0x93DED`; the value of `r14` is not traced) | a `0x93Dxx` word, probably the service ring pointer (ASSUMED) |
| `r0` loaded from the voice record (`dm(0, i3)` / `dm(1, i3)`: record offsets `+0x20`, `+0x21`) | `0x1C123B`, `0x1C2342`, `0x1C23AD` (`i2 = r1`) | the voice's own output walk pointer, stored back by the SY itself (`dm(1, i3) = r0` at `0x1C123D`, `dm(0xFFFFFFEA, i3)`) |
| `r0` returned by the voice kernel call `call (m8, i8)` | `0x1C0784` | kernel output pointer |
| `i5` / `i4` copies | `0x1C1442`, `0x1C146B`, `0x1C140E` | the same walk |

Nothing here is a window address by construction (the initial value of the record fields is not shown, ASSUMED). The one way the walk could enter the window is a record field `+0x20 / +0x21` (or the kernel pointer `i8`) holding a window address. The ARM senders of D219 reach record word offsets up to `0x22`, so fields `+0x20`/`+0x21` are inside their reach, **but** [arm-dsp-capture](arm-dsp-capture.md) (D124: 384 recalls, 149 played voices) found no ARM word in the window and no sample address or id sent; the SY also moves the pointer itself (`r0 = dm(0, i3)` then `dm(1, i3) = r0` at `0x1C1239..0x1C123D`). So a window pointer would have to be an ARM data word that the 119 program census did not see (ASSUMED not to exist).

## 3. The reader side, to rule out a mis-identified table

`0x1C0679..0x1C06E0` (the only reader, 28 pair loop, `i5 = 0x9354A`): `r12 = DM(m5, i5)` and `r2 = DM(m6, i5)`, where `m5 = fext(r13, 16 bits at 0)` and `r1 = fext(r13, 16 bits at 16)` select the table word and the half (`r12 = fext r12 by r1`, then `funpack`), `r13` being the ARM word at `DM(0x9219E + k)`. These are **loads**: the tool lists no store through `i5` between `0x1C0679` and the end of the loop. Beside the table the SY keeps the ping-pong output buffers: `DM(0x9358E) = 0x934AA` or `0x934FA`, `DM(0x93590) = 0x932CA` or `0x933BA`; the second buffer `0x934FA + 0x50` ends exactly at `0x9354A`, the first table word (VERIFIED, listing `0x1C0596..0x1C05B6`). The zero loop `0x1C0752` clears `0x78` long words from `DM(0x93590)`, which spans `0x932CA..0x934AA`, never the table.

## 4. Verdict

**Writer not found; the twelfth negative result** (tenth hunt, after the eleven of D293). Eliminated by this angle: any SY **store site** that names the table by literal, by a literal base, or by a base loaded from a fixed word. What remains for the window is a pointer that the SY itself would have to receive from an ARM data word (not seen in D124), or a writer outside the SY image and the ARM message path (flash content, SPI DMA opcode 9, D219 lead 5). `--sample-pitch fw` stays opt-in (D65); no default, golden or `render_hash` moves.

## 5. Limits

| Item | Status |
|---|---|
| The tracker is linear and resets at flow changes, so 573 stores stay unresolved (471 through `i2`, traced by hand above) | the census is a lower bound of what is excluded, ASSUMED approximation |
| Only the code image `0x1C0300..` of `sy2.lst` is covered; code a message could place into DM and execute is not in the listing | not excluded |
| The SMP image has its own listing; not scanned here | D219 s2 |

## Implications

- The SY has no store that can name `DM(0x9354A + k)` except through a pointer that an ARM data word would have to carry; with D124 and D219 this leaves hardware state not present locally (flash content) or the premise itself (is a non-zero `e` read on hardware at all, which the firmware oracle cannot answer without LLE playback of a real sample note).

## Follow-ups

1. Resolve the 471 `i2` sites with an interprocedural tracker (record fields `+0x20 / +0x21`, kernel return pointer) over the listing.
2. D219 lead 5: SPI DMA opcode 9 with a flash model; and the SMP gate trigger (OQ22).

Reproduce:

```bash
python tools/sy_store_census.py target/oracle/sy2.lst --list
uv run pytest tools/tests/test_sy_store_census.py
```
