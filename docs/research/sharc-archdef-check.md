# SHARC memory map and registers checked against the CCES ArchDef

Checked: 2026-11-29.
Sources: CCES 2.12.1 `System/ArchDef/ADSP-21489-memory.xml` (alias sets of the address spaces), `ADSP-214xx-core.xml` (universal registers with their 7-bit codes), `ADSP-2148x-extended.xml` (IOP registers with data-memory addresses); model `crates/nord-sharc/src/core/{memory,isa,sdram,mod}.rs`, `visa/regs.rs`, `periph/spi_boot.rs`.
Question: do the address windows, universal register codes and IOP register addresses of the model agree with ADI's own device description?

## Method

`python tools/check_cces_archdef.py` reads the three XML files from the local CCES install (never copied into the repository, D20) and compares them with the model's constants. `tools/tests/test_check_cces_archdef.py` pins the parsers and each check with synthetic input (a wrong constant is reported), and runs the real check when CCES is installed.

## Findings

| Check | Result |
|---|---|
| IOP window `IOP_WORDS = 0x40000` | equals the core MMR alias set `0..0x3FFFF` |
| `SHORT_WORDS = 0x100000..0x200000` | equals the union of the four contiguous 16-bit L1 block views |
| `SRAM_WORDS = 0x90000..0x100000` | inside the 32-bit L1 block views `0x80000..0xFFFFF` |
| `ISA_BASE = 0x8C000` | inside the 48-bit view of block 0 (`0x80000..0x95554`) |
| external delay-line window `0x08000000` + 1 MiB | inside the 32-bit SDRAM/async space `0x200000..0x0FFFFFFF` |
| 125 universal registers with codes `0x00..0x7F` | names and codes equal `ureg_name` of `visa/regs.rs` (`PX1`, `PX2` and the `?` code are not universal entries in the ArchDef) |
| 7 IOP constants (`IISPI`, `IMSPI`, `CSPI`, `CPSPI`, `SPIDMAC` and others) | equal the ArchDef addresses |

No difference found. The memory map note: `memory.rs` says "blocks 1 to 3" for `SRAM_WORDS`, but the range starts at `0x90000`, inside block 0 (`0x80000..0x9FFFF`); the part below `0x90000` is the ISA instruction store.

## Implications

* The `ureg_name` table, the window constants and the SPI boot register addresses are VERIFIED against ADI's device description.
* The windows are the 21489 map. The FX, PNO and ORG chips are ADSP-2157x; their map is not in this file (see `periph-header-check.md`).

## Follow-ups

* Bean `ns4-9dsz`: the same for the remaining 2157x register blocks.
