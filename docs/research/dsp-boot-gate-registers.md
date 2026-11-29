# DSP boot gate registers named against the CCES headers

- **Checked:** 2026-11-29
- **Sources:** CCES 2.12.1 `SHARC/include/sys/ADSP_21571.h` (`REG_*`, `BITP_*`; local install, not committed: licence, cite file and symbol); the five DSP images of OS v1.66 (`python tools/ns4_dsp_images.py target/fw_unpacked/bank0_CODE.bin --out DIR`, listing with `target/release/sharc-disasm IMAGE 0 SIZE`); the presets in `crates/nord-sharc/src/runner/live_presets.rs` and `fx_run.rs`; ORG Core 1 spin count in `live_presets.rs` (`org1_preset`).
- **Question:** Audit row A17 of [lle-assumptions-audit](lle-assumptions-audit.md) (bean `ns4-lla9`): which register and which bits does each boot wait loop test, and are the preset words (`--dev` values) the values those tests need?

## Result

| Address | CCES name | Preset value | Bits (CCES `BITP_*`) | What the firmware tests | Tag |
|---|---|---|---|---|---|
| `0x3108D008` | `REG_CGU0_STAT` (`CGU0` base `0x3108D000`, `ADI_CGU0_BASE`) | `5` | bit 0 `PLLEN` and bit 2 `PLOCK`; `PLLBP` (1) and `CLKSALGN` (3) clear | `USTAT1 = DM(...); BIT CLR USTAT1 0xfffffff0; BIT XOR USTAT1 0x5; IF NOT_TF JUMP` in every image (twice each: FX `0x7C2`, `0x84E`; PNO `0x66A`, `0x6F6`; ORG `0xB722`, `0xB7AE`; second sections at `0x151BA`, `0x2E17E`, `0x3003A`): the low nibble must equal 5 | VERIFIED (instruction text; the preset value is exactly the tested value) |
| `0x3108C06C` | `REG_RCU0_MSG` | `0x400` | bit 10 `C2IDLE` ("Core 2 Idle") | `BIT TST USTAT1 0x400; IF NOT_TF JUMP` (FX `0x5E90`, PNO `0x68B6`, ORG `0x118A6`), Core 1 only | VERIFIED (bit), EMPIRICAL (it is a wait: ORG core 1 reads it 732,904 times in 2,000,000 steps without it) |
| `0x3108C00C` | `REG_RCU0_CRSTAT` | `4` | bit 2 `CR2` (core 2 reset output) | after the `RCU0_MSG` test: clear `CR2` in `CRSTAT`, set `CR2` in `REG_RCU0_CRCTL` (`0x3108C008`), test `CRSTAT.CR2`, clear `CRCTL.CR2` | VERIFIED (bit, instruction text), ASSUMED (that the read-back of `CRSTAT` follows `CRCTL`: the preset stores the value) |
| `0x282C0380`, `0x28AC0380`, `0x28300B00`, `0x28B00B00` | no register: the **multiprocessor window of the other core's L1** (below) | `1` | whole word | `R3 = DM(addr); R3 = PASS R3; IF EQ JUMP` (FX `0x20BA`, `0x16A7A`; ORG `0xB9E6`, `0x302EA`): a non-zero word lets start-up continue | VERIFIED (alias, see below); ASSUMED (that the peer's word is non-zero when the peer is ready) |

## Findings

1. The CGU word is not "enough to boot": the code masks the low nibble and compares it with 5, so `PLLEN | PLOCK` with bypass and clock-alignment clear is the only accepted value. The preset is derived, not tuned.
2. The reason ORG core 1 does not idle under the `org` preset is the `RCU0_MSG` wait: Core 1 polls `C2IDLE` (bit 10), which on the real chip Core 2 raises when its own start-up finishes. The `org` preset runs only Core 2, so nothing ever sets it (`org1_preset` carries `0x3108C06C = 0x400`).
3. `docs/research/sharc-chip-identity.md` P8 and `dsp-image-hunt.md` named `CGU0_STAT` as `0x3108D004`. In the header `0x3108D004` is `REG_CGU0_PLLCTL`; `CGU0_STAT` is `0x3108D008` (`REG_CGU0_DIV` is `0x3108D00C`). Corrected in `sharc-chip-identity.md`.
4. **The `0x28xxxxxx` words are the other core's L1, not an external device.** CCES `SHARC/lib/src/libcc_src/address_translation.h` defines for the SC573 family (the 21571 is its SHARC-only sibling) `SHARC_L1_START_ADDRESS 0x00240000`, `SHARC_L1_END_ADDRESS 0x0038FFFF`, `SHARC0_L1_MP_P1_OFFSET 0x28000000` and `SHARC1_L1_MP_P1_OFFSET 0x28800000`: an address `0x28000000 + a` (SHARC0, Core 1) or `0x28800000 + a` (SHARC1, Core 2) reads the L1 byte address `a` of that core. The firmware's own word addresses are `a / 4`, so:

   | Window address | Core | L1 byte address | Core's own word address | Neighbour |
   |---|---|---|---|---|
   | `0x282C0380` | Core 1 | `0x2C0380` | `DM(0xB00E0)` | ORG mailboxes `0xB00E1` (Core 1), `0xB00E2` (Core 2) |
   | `0x28AC0380` | Core 2 | `0x2C0380` | `DM(0xB00E0)` | same |
   | `0x28300B00` | Core 1 | `0x300B00` | `DM(0xC02C0)` | FX mailboxes `0xC02C1`, `0xC02C2` |
   | `0x28B00B00` | Core 2 | `0x300B00` | `DM(0xC02C0)` | same |
   | `0x282C0504` (`PEER_COUNTER`, `fx_run.rs`) | Core 1 | `0x2C0504` | `DM(0xB0141)` | the Core 1 counter the audit row A10 names |

   The arithmetic matches without a free parameter: `PEER_COUNTER` is exactly the `DM(0xB0141)` that bean `ns4-lla9` and `fx_run.rs` already call Core 1's counter, and the other two words sit directly before the mailbox words. So each core waits on a flag in the other core's memory next to the mailboxes, and the presets stand in for the peer's store. (The `0x28240000` and `0x28AC0000/01E0` addresses in `epdma.rs` and `sharc_pass.rs` fall in the same windows, so they are probably L1 buffers of a core too; not checked.)
5. The CCES simulator cannot confirm any value (no peripheral model: `sharc-chip-identity.md` section 6), so these are static facts about the firmware's tests, not measured chip behaviour. What the real chip returns at power-up stays unmeasured; the firmware only needs the values above.

## Implications

- `live_presets.rs` and `fx_run.rs` comments now name the registers and bits; behaviour is unchanged.
- A17 is settled for the three `0x3108xxxx` words and for what the four `0x28xxxxxx` words are (peer L1). Still open: who writes the peer's word and when (a non-zero store in start-up code of the peer, not yet traced), boot lengths, and the plain-memory store of other `0x3xxxxxxx` registers (`core/memory.rs`).

## Follow-ups

- Trace the writers of `DM(0xB00E0)` and `DM(0xC02C0)` in each core (an `AccessLog` run of the start-up) and check that the stored value is the preset's 1.
- Map `0x28000000..0x288FFFFF` to the other core's L1 in the engine (both cores are loaded in the LLE engine), so Core 2 reads Core 1's live `DM(0xB0141)` and the gate words instead of `FxPeer` and presets; closes the A10 criterion and removes the `devs` gates.
- Let a Core 2 run raise `RCU0_MSG.C2IDLE` itself when both ORG cores are loaded, instead of presetting the word.
