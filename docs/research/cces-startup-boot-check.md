# ADI start-up code and loader kernels against the model's boot assumptions

- **Checked:** 2026-12-01
- **Sources (local, not committed: licence, D20, D128):** CCES 2.12.1 `SHARC/ldr/*.dxe` (41 prebuilt loader kernels, 32 with a `seg_ldr` section of 50 or more words), `SHARC/lib/src/crt_src/{214xx_hdr,SC5XX_hdr,int_vector_code_214xx,int_vector_code_SC5XX}.asm` (assembled with `easm21k` in a temporary directory); the five DSP images of OS v1.66 (`target/DSP/dsp_image_*.bin`, `python tools/ns4_dsp_images.py`) and the flat FX SRAM image (`tools/ns4_dsp_ldr.py --sram`). Tool: `python tools/check_cces_boot.py {kernels,vectors,windows}` (tests: `tools/tests/test_check_cces_boot.py`). Only counts and indexes are printed and recorded here. Bean `ns4-v359`.
- **Question:** [audio-clock](audio-clock.md) compared the SY1SY2 and SMP boot kernel with the `489_spi` kernel only, and [sharc-interrupt-vectors](sharc-interrupt-vectors.md) left `214xx_hdr.asm` open. Which ldr kernel is the firmware's, how do the start-up files relate to the firmware, and does the model's boot assumption (entry at the reset slot, vector layout) hold?

## Result

| Question | Measurement | Status |
|---|---|---|
| Which kernel is the firmware's boot kernel? | The first 256 ISA words of SY1SY2 and SMP are identical (256 of 256). Against the 32 kernels with a `seg_ldr` section: `469_spi`, `479_spi` and `489_spi` all share **153 of 204 words** (139 non-zero) with it; the next best, `369_spi`, `371_spi` and `375_spi`, share 94 (86 non-zero); the zlib, PROM and link kernels 5 to 46 | VERIFIED (`check_cces_boot.py kernels`) |
| Is it specifically `489_spi`? | **Not decided by the words.** The three kernels tie. Pairwise they are not equal: `479_spi` and `489_spi` share 201 of 204 words, `469_spi` shares 176 with each. The 51 words where the firmware differs from `489_spi` (`0x1C`, `0x1E`, `0x28`, `0x2A`, `0x91..0x94`, `0x97..0x99`, `0x9C..0x9E`, `0xA1..0xA4`, `0xA7..0xA9`, `0xAC..0xAF`, `0xB2..0xCB`) are the same 51 for `479_spi` (`469_spi`, which is longer, differs in 63), so the three words where 479 and 489 differ (`0xAE`, `0xB9`, `0xBD`) lie inside that region. "`489_spi`" in [audio-clock](audio-clock.md) stays true as "the 479/489 SPI kernel"; the ADSP-21489 file is the natural source (same part), the 479 file is indistinguishable by this comparison | VERIFIED (tie), `489_spi` as the unique source ASSUMED |
| What does the firmware add? | Words `0xCC..0xDB` (16 words) exist only in the firmware (user init tail, zero loops over internal RAM, `RTS`); the other differences are four jump targets, the `PMCTL` block and the user init tail, as recorded in [audio-clock](audio-clock.md) | VERIFIED (indexes) |
| Model entry: ISA `0x8C005` (`sharc-run --isa`) | Word 5 of every `*_spi` kernel is the first non-zero word (a delayed call to the user-init routine), words 0 to 4 are NOPs, as in the firmware | VERIFIED |
| Does the firmware contain ADI's start-up code? | 8-byte windows of the executable sections of `214xx_hdr` (214 windows), `int_vector_code_214xx` (176), `SC5XX_hdr` (265) and `int_vector_code_SC5XX` (89), at every parcel offset, searched in the five images: **0 hits**, control (xor `0x5A`) 0 | VERIFIED. The C run-time entry (`___lib_start`, `___lib_setup_c`, `main`) is not used: the firmware's start-up code is Clavia's |
| 2157x vector table layout | ADI `int_vector_code_SC5XX` is 128 ISA words (32 vectors of 4): 50 NOP, 36 `RTI`, 23 jumps, 19 other. The firmware table at byte `0x240000` of the FX SRAM image is also 128 words: **word 5 is an absolute jump to the entry** (`0x1211E3`, as in ADI's table where word 5 is a jump to `___lib_start`), unused slots are PC-relative jumps to themselves (119 jump slots, 4 NOPs, 1 `RTI`, 4 other) | VERIFIED (reset slot 5 and table size); unused-slot policy differs by design |

## Implications

- No model change: the entry (reset slot 5), the vector table location and size, and the kernel provenance all agree with ADI's files. The boot model never relied on the C run-time start-up, and the images contain none of it (0 hits).
- The 214xx kernel statement of [audio-clock](audio-clock.md) is refined: the firmware kernel equals the common `469/479/489_spi` loader, not specifically the `489_spi` build; nothing in the model depends on the difference.
- `sharc-interrupt-vectors.md` follow-up on `214xx_hdr.asm` is closed.

## Follow-ups

- `___lib_setup_c` (the run-time set-up that the start-up file calls) lives in the pre-built library, not in the install's sources; it could be compared if the `.dlb` is disassembled (not done, not needed while the firmware does not call it).
- The three tied kernels differ in 3 words; the firmware's own `PMCTL` words are Clavia's, so no further identification is possible.
