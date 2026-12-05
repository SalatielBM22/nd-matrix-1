# B3 processor `0x121E2B` on the firmware machine, and what it says about the Leslie ring gap

**Checked:** 2026-12-05
**Sources (local, never committed):** the PNO core 1 image `target/PNO/core1_sram.bin`, `sharc-chain` (oracle), the ARM boot log `target/bulk/pno_core1.script`, the ARM capture `tools/organ_fb_pass.py script --model 0` (model 0 install, key-down 60 64 67, drawbars `888000000`), the user's OS v1.66 update file (`NS4_WAVE_TABLES`). Tracked derived data (class D, our own capture): [b3-fw-install-delta.csv](data/b3-fw-install-delta.csv) (40 words), [b3-fw-chord-delta.csv](data/b3-fw-chord-delta.csv) (131 words), [b3-fw-chord-golden.csv](data/b3-fw-chord-golden.csv) (48 calls of oracle output).
**Question:** can the B3 processor `0x121E2B` run bit exact like the Bass processor `0x122296` and the Farfisa processor `0x122B85` ([organ-farfisa-bass](organ-farfisa-bass.md) s13 to s20), and does it or its stream explain the Leslie ring DMA gap behind the B3 presence residual (mid +3, brilliance +5 dB, one lone-note clip, [audio-remaining](audio-remaining.md) item 9)?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. Answer in short

| Item | Result | Tag |
|---|---|---|
| Python listing VM on `0x121E2B` | The listing (452 instructions) needed two forms the VM lacked: `if gt` (conditional move on `AN = AZ = 0`, one instance, `if gt r4=r3`) and the **float** `clip Fx by Fy` (`f4=clip f4 by f3`). Added to `tools/sharc_listing_ext.py` (`PE_COND`, float clip). Generator `0x121BBE` + processor replay: **200 of 200 calls, 0 differing output or ring words, 0 differing memory words** (`tools/organ_replay.py replay`, chord 60 64 67) | VERIFIED (run) |
| Rust rows | The decoder maps `if gt` to condition code 2 and `clip f.. by f..` to `alu_op::FCLIP`; the executor keeps a false PE's registers per code (`exec::cond_ok`). The 1,118 rows of `0x121E2B` are decoded from the user's update file at setup time (D128); nothing of the listing is tracked. | VERIFIED (`image.rs` test: 1,118 rows, FNV `237b7b309a5dc1ba`) |
| Bit exactness in Rust | 48 calls of generator + `0x121E2B` on the compiled programs: **every output word equals the oracle** (`b3_processor_is_bit_exact_against_the_oracle_golden`, needs the update file); more than 40 of the 48 calls have an output above 1e-6 (asserted), so it is a sounding chord, not silence | VERIFIED (test) |
| What the B3 state needs beyond the Bass image | 40 DM words ([b3-fw-install-delta.csv](data/b3-fw-install-delta.csv)). The dry gain `DM 0xB44C0 = 1.0` is the one that matters: **the ARM boot log writes it** (`pno_core1.script`, three times), so the "dry gain writer" of OQ18 / [organ-b3-tail](organ-b3-tail.md) is the boot; the Bass image (model 5 state) holds 0. Without these words the output is exactly 0. | VERIFIED (run) |
| Model 0 install against model 5 install | Captured with the same settled emulator the two scripts differ in **one** word (`DM 0xC01E6`, the slot routine pointer `0x121E2B` / `0x122296`) | VERIFIED (run, `cmp` of the two scripts) |
| Where the processor writes (60 calls) | `0x95550..51`, `0x95558..59`, ring bookkeeping `0xB33BA..C1`, state and delay words `0xB4283..AD`, `0xB44B4..EA`, `0xB45C6..D9`, `0xB46A0..0B`, `0xC02A3..C2`, `0xC0323..64`, and the slot stream `0xC00EA..ED`. **No write** to `0xB0078..8B` (the Leslie audio input lane), `0xC2E06` (chain pair), or the Leslie rings `0xE31xx` / `0xE35xx` | VERIFIED (VM write diff, 60 calls) |

## 2. Reading for the Leslie ring DMA gap

The B3 processor output goes only to the pass stream `DM 0xC00EA` (two frames per call), and the Leslie feeds (`0xB0078..`, `0xC2E06`, [b3-leslie-feed](b3-leslie-feed.md)) are not touched by it. So the gap is not hidden inside `0x121E2B`: it stays what [b3-leslie-pno-lane](b3-leslie-pno-lane.md), D171, D172 and D190 found, a missing **chain install** (`0x1256AD` is never linked into a chain head on PNO core 1, 0 of 2,441 passes with the real ARM). This session made no new run that links it; the ring DMA model (`--ring-dma`, D126) stays a placeholder and nothing about the Leslie is ported.

What the port does change for the presence residual: the processor stage is now available at bit exact level as the B3 tail (instead of the 34 point amplitude table of [b3-tail-bootstate](b3-tail-bootstate.md)), so a later engine wiring can drop the table. Mid +3 / brilliance +5 dB and the lone-note clip cannot be measured from it: the engine wiring (key-down tables for the drawbar and percussion items per key, window and `G` state as done for the Bass in [organ-farfisa-bass](organ-farfisa-bass.md) s10 to s12) is not written, so there are **no before / after B3 clip scores** and no default flips.

## 3. Reproduce

```bash
# oracle state (about 90 s of ARM emulation each)
uv run --with unicorn --with numpy python tools/organ_fb_pass.py script target/fw_unpacked/bank0_CODE.bin \
    target/fw_unpacked/bank0_SRAM.bin cap0.script --model 0 --keys 60,64,67 --cache target/settled.snap
# script = boot log (no sentinels) + cap0 (no sentinels); full0.script = same with --keys ""
python tools/organ_replay.py replay target/PNO/core1_sram.bin b3_m0.script \
    --gen 0x121bbe:0x121e28:I0=0xc00f2,I1=0xb52c7 --proc 0x121e2b:0x122293:I0=0xc00ea,I1=0xb472c --calls 200 --exe target/release/sharc-chain
python tools/organ_bass_fw_gen.py delta target/PNO/core1_sram.bin full0.script b3-fw-chord-delta.csv --script2 b3_m0.script --proc-model b3
python tools/organ_bass_fw_gen.py golden target/PNO/core1_sram.bin b3_m0.script b3-fw-chord-golden.csv --calls 48 --proc-model b3
```

## 4. B3 key-down against the Bass key-down for the same chord (2026-12-05, scoping of the B3 stage)

Both deltas are the DM words the ARM writes for key-down 60 64 67 ([b3-fw-chord-delta.csv](data/b3-fw-chord-delta.csv), drawbars `888000000`; [bass-fw-chord-delta.csv](data/bass-fw-chord-delta.csv)), compared by address window (`M` lines, 131 and 209 words):

| Window | B3 words | Bass words | Same address | Same value |
|---|---|---|---|---|
| generator weights `0x95122..0x951F0` | 22 | 22 | 22 | **22** |
| window 1 `0x951F1..0x95240` | 8 | 22 | 8 | **8** |
| window 2 `0x95241..0x952FF` | 3 | 3 | 3 | **3** |
| per-key section words `0x954E0..0x955FF` | 60 | 100 | 60 | 20 |
| voice records `0xB4000..0xB43FF` | 36 | 60 | 36 | 33 |
| `G` words `0xB44C0..0xB4500` | 2 | 2 | 2 | 1 |

VERIFIED (run, `docs/research/data` files). Reading (ASSUMED): the generator weight rule `T[note][n]` of [organ-farfisa-bass](organ-farfisa-bass.md) s12 is shared with the B3 (identical for the chord); the B3 writes only the window words of the active drawbar footages (a subset of the Bass words, same values); the section words, voice records and `G` differ and need their own rule. So the B3 stage is the Bass stage with window tables per drawbar footage and percussion item, plus the section, voice and `G` rules, validated against oracle chords of several drawbar settings. Not started: the ARM captures per key and drawbar setting (about 90 s each) and the rules; PR 837 (percussion words) has not landed. The Leslie chain install (D171, D172, D190) was not attacked further: section 2 stands.

## Implications

- The B3 processor is bit exact in the firmware machine; the generator is shared with the Bass, so a B3 stage needs only the key-down state of the B3 items.
- OQ18's "B3 needs the dry gain `DM 0xB44C0`" is answered: the boot writes it.
- The Leslie ring gap is not in the processor; it remains the chain install.

## Follow-ups

- Wire a B3 stage opt-in (key-down tables per key for the nine drawbar items and the percussion items, release, resync), then re-run the D22 / D225 comparison on the clip and report before / after scores.
- Drawbar and percussion settings other than `888000000` are not in the golden.
- Real time cost of `0x121E2B` on the compiled executor was not measured here.
