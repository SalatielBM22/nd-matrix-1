# ADSP-2157x memory map and register bits against the CCES ArchDef

Checked: 2026-12-04.
Sources: CCES 2.12.1 `System/ArchDef/` files `ADSP-21571-memory.xml`, `ADSP-21489-memory.xml`, `ADSP-214xx-core.xml`, `ADSP-215xx-core.xml`, `ADSP-21571-registers.xml`, `ADSP-2148x-extended.xml`; model `crates/nord-sharc/src/core/{memory,sdram,stacks,sysregs,mod}.rs`, `core/periph/{l2,ringdma,spi_boot,epchain,sru_table,sc57x,sec,spi2,dma,glue}.rs`, `runner/{live_presets,fx_run,pass}.rs`, `harness.rs`, `audio_clock.rs`.
Question: do the 2157x (FX, PNO, ORG) memory map, the SHARC+ status-register bits and the register addresses and fields the model uses agree with ADI's own device description? Bean `ns4-ckhc`; follows [sharc-archdef-check.md](sharc-archdef-check.md), which covered the ADSP-21489 windows, the 125 universal register codes and 7 IOP addresses.

## Method

`python tools/check_cces_archdef_plus.py` reads the XML files from the local CCES install (never copied into the repository, D20) and the Rust sources of the model, and prints one `ok`, `info` or `DIFF` line per comparison (only names, addresses and small integers). `tools/tests/test_check_cces_archdef_plus.py` pins each check with synthetic input (a mutated model value is a DIFF) and runs the real check, including a mutated copy of `l2.rs`, when CCES is installed. The script is a no-op without CCES. Result: **405 ok, 0 DIFF, 11 info**.

## Result

| Area | Compared | Result |
|---|---|---|
| L2 RAM | `l2::BASE`, `l2::BYTES` against `L2 RAM 8-bit (BW)` | `0x20000000`, 1 MiB: equal |
| L2 window | `sdram::BASE`, `WORDS`, `LOADER_BASE` against `L2 RAM 32-bit (NW)` | `0x08000000`, `0x40000` words, loader `0x20000000`: equal; NW bytes = BW bytes. The "delay-line window" is the NW view of L2 |
| Core MMR window | `IOP_WORDS` against `SHARC Core MMRs 32-bit (NW)` | `0x40000` words: equal |
| L1 blocks | the four `L1 32-bit (NW)` blocks against `SRAM_WORDS` | all inside `0x90000..0x100000`; populated words `0x18000` of the model's flat `0x70000` |
| L1 aliases | both cores, four blocks: byte alias `0x28000000 + 0x800000 k + 4 x NW`, size 4 x NW, MP normal-word alias `0x0A000000 + 0x200000 k + NW` | 16 + 9 equal; `ringdma::DMA_BASE` `0x0A000000` is that MP offset |
| Cores | segment lists of `P1` and `P2` | identical |
| Preset aliases | every `0x28xx_xxxx` address of `live_presets.rs`, `fx_run.rs` | each inside an MP byte-alias segment (6) |
| System MMRs | 14 addresses of `0x30xx_xxxx`/`0x31xx_xxxx` the model uses | each is a register of `ADSP-21571-registers.xml` (`SEC0_GCTL`, `SEC0_CSID1`, `TRU0_SSR0`, `CGU0_STAT`, `RCU0_MSG`, `LP1_CTL`, `FIR0_CTL1`, ...) or the `SPI2_` block base, and inside `0x30000000..0x31143FFF` |
| Status bits | `PCFL`, `PCEM`, `SSOV`, `SSEM`, `LSOV`, `LSEM` (STKY), `NESTM`, `IRPTEN`, `PEYEN` (MODE1, MMASK reset), `TIMEN` (MODE2), `SPIHI_VECTOR` as `IRPTL_P1I` | equal in `ADSP-214xx-core.xml` and, except IRPTL, in `ADSP-215xx-core.xml` |
| SHARC+ ASTAT/STKY | stored bits `ASTAT_EXTRA_PLUS`, `STKY_WRITABLE_PLUS` (measured on the 21571 simulator) | every stored bit is a defined XML field; the only defined bit not stored is `SF` (bit 14), as measured |
| SPI boot, EP DMA | `SPIDMAC` bits 0, 1, 2, 15, `DMAC0` `DEN`, five addresses | equal |
| SRU | 41 registers, 301 comparisons of address and field position (`sru_table.rs` against `ADSP-2148x-extended.xml`) | equal except the three disagreements below |

## Disagreements and open facts (no model change)

| Item | Model | XML | Reading |
|---|---|---|---|
| `SRU_CLK4` bits 14:10 | no field | `SPDIF_EXTPLLCLK_I` | The generator sources (`ADSP-21489-sru.xml`, `def21489.h`, `sru21489.h`) agree with the model; the ArchDef extended file is shared by the 2148x family. Decoder display only (a route in those bits is not named). Open |
| `SRU_FS3` bits 29:25 | no field | `SPDIF_RX_I` | same |
| `SRU_DAT5` bits 29:24 | `DIR_I` | no field | The 214xx hardware reference lists `DIR_I (29-24)` in `SRU_DAT5`; the model is right |
| `STKY` writable bits (21489) | `0xF81FFFFF` (bits 3, 4, 10..16, 27..31 too) | only bits 0..2, 5..9, 17..20 are fields | the census diff measured the simulator keeping them; hardware behaviour is not in the XML. Unchanged |
| `MODE1` on SHARC+ | stores every bit | no `CSEL` (bits 18:17), adds `SELPE`, `SINEST`, `IPERREN`, `DPERREN`, `SPERREN` (31..27); `MODE2` adds `SNEN` (0), `SLOWLOOP` (7), has no `IRQ0E..IRQ2E` | measured on the 21571 simulator: writes keep `0xF9E7FCFF` (MODE1) and `0x003801F9` (MODE2), VERIFIED ([sharc-mode-pcstk](sharc-mode-pcstk.md)) |
| `PCSTK` on SHARC+ | plain address, empty `0x7FFFFFFF` | 26 bits: `ISINT` 25, `ISCALL` 24, `RTNADDR` 23..0 | measured on the 21571 simulator: a `CALL` entry is a plain address, a write keeps 32 bits, `RTS` uses 23..0, VERIFIED ([sharc-mode-pcstk](sharc-mode-pcstk.md)) |
| `IRPTL`/`IMASK` bit numbers on SHARC+ | not checked here | `ILADI` 8, `PARI` 3, `ILOPI` 4, `SECI` 15, `RINSEQI` 20, `SOVFI` 7, `TMZHI` 11, `BKPI` 12 differ from the 21489 layout | owned by the interrupt-vector work (`core/vectors.rs`); recorded for it |
| L1 gaps (21571) | flat `0x90000..0x100000` stores accesses between the four blocks | 96K of 448K normal words are populated | ASSUMED (tagged in `memory.rs`); the firmware was not seen to touch the gaps |

The XML gives no reset values for the core registers; the seven reset values of `ADSP-21489-registers.xml` (`SDCTL`, `SDRRC`, `AMICTL1`, `AMICTL3`, `EPCTL`, `SYSCTL`, `PMCTL1`) belong to registers the model does not implement, and the SRU reset values come from `def21489.h` (`sru_table.rs`).

## Implications

* The 2157x map the model uses is VERIFIED: L2 (1 MiB at `0x20000000`, `0x08000000` words), the core MMR window, the L1 alias arithmetic (`DM(0xB00E0)` of core 2 is `0x28AC0380`) and every system address constant. `sdram.rs` no longer says the window's device is unidentified.
* The bit positions of the stack, interrupt-enable, timer and SIMD bits are VERIFIED for both families.
* No model value was wrong, so no fix and no failing-first test was needed. `sysregs::tests::system_register_codes_follow_the_archdef_names` ties `read_sys`/`write_sys` to the XML-verified register names.

## Follow-ups

* MODE1/MODE2 write-readback and `PCSTK` were measured later: [sharc-mode-pcstk](sharc-mode-pcstk.md).
* For the interrupt-vector work: the SHARC+ `IRPTL` bit names above.
