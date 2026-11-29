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
| `0x282C0380`, `0x28AC0380`, `0x28B00B00`, `0x28300B00` | none: not a register of the 21571 header (no `0x28xxxxxx` symbol in `ADSP_21571.h` or `_device.h`) | `1` | whole word | `R3 = DM(addr); R3 = PASS R3; IF EQ JUMP` (FX `0x20BA`, `0x16A7A`; ORG `0xB9E6`, `0x302EA`): a non-zero word lets start-up continue | ASSUMED (external window word, set by the ARM or the board; source unknown) |

## Findings

1. The CGU word is not "enough to boot": the code masks the low nibble and compares it with 5, so `PLLEN | PLOCK` with bypass and clock-alignment clear is the only accepted value. The preset is derived, not tuned.
2. The reason ORG core 1 does not idle under the `org` preset is the `RCU0_MSG` wait: Core 1 polls `C2IDLE` (bit 10), which on the real chip Core 2 raises when its own start-up finishes. The `org` preset runs only Core 2, so nothing ever sets it (`org1_preset` carries `0x3108C06C = 0x400`).
3. `docs/research/sharc-chip-identity.md` P8 and `dsp-image-hunt.md` named `CGU0_STAT` as `0x3108D004`. In the header `0x3108D004` is `REG_CGU0_PLLCTL`; `CGU0_STAT` is `0x3108D008` (`REG_CGU0_DIV` is `0x3108D00C`). Corrected in `sharc-chip-identity.md`.
4. The CCES simulator cannot confirm any value (no peripheral model: `sharc-chip-identity.md` section 6), so these are static facts about the firmware's tests, not measured chip behaviour. What the real chip returns at power-up stays unmeasured; the firmware only needs the values above.

## Implications

- `live_presets.rs` and `fx_run.rs` comments now name the registers and bits; behaviour is unchanged.
- A17 is settled for the three `0x3108xxxx` words (names, bits, why core 1 waits). Still ASSUMED: the four `0x28xxxxxx` gate words (source), boot lengths, and the plain-memory store of other `0x3xxxxxxx` registers (`core/memory.rs`).

## Follow-ups

- Find what writes the `0x28xxxxxx` words on the board (ARM boot code or an external device) from the ARM image.
- Let a Core 2 run raise `RCU0_MSG.C2IDLE` itself when both ORG cores are loaded, instead of presetting the word.
