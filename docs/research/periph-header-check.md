# DSP peripheral model checked against the CCES headers

- **Checked:** 2026-11-29
- **Sources:** CCES 2.12.1 `SHARC/include/sys/ADSP_21571.h` and `ADSP_21571_device.h` (local install, not committed: licence, cite file and symbol); `crates/nord-sharc/src/core/periph/{sc57x,dma,spi2}.rs`.
- **Question:** Which constants of the SPI2, DMA, TRU and SEC models does the header settle, and which stay ASSUMED?

## Result

| Item (model) | Header symbol | Value | Status |
|---|---|---|---|
| SPORT0..3 A/B DMA channels `DMA0..7` at `0x31022000 + 0x80n` | `ADI_DMA0_BASE .. ADI_DMA7_BASE` | `0x31022000`, `0x31022080` .. `0x31022380` | VERIFIED |
| SPI2 TX / RX DMA `0x31046200` / `0x31046280` | `ADI_DMA26_BASE`, `ADI_DMA27_BASE` | same | VERIFIED |
| LP1 DMA `0x30FFF080`, LP1 `0x30FFE100` | `ADI_DMA36_BASE`, `ADI_LP1_BASE` | same | VERIFIED |
| SPI2 `0x31044000` | `ADI_SPI2_BASE` | `0x31044000` | VERIFIED |
| TRU `0x3108A000`, `SSRn` at `+4n` | `ADI_TRU0_BASE`, `REG_TRU0_SSR0` `0x3108A000`, `REG_TRU0_SSR28` `0x3108A070` | `28 * 4 = 0x70` | VERIFIED |
| TRU master ids SPORT `20 + n`, SPI2 TX 32, SPI2 RX 33, LP1 40 | `TRGM_SPORT0_A_DMA .. TRGM_SPORT3_B_DMA`, `TRGM_SPI2_TXDMA`, `TRGM_SPI2_RXDMA`, `TRGM_LP1_DMA` | 20..27, 32, 33, 40 | VERIFIED |
| TRU slave ids SPORT `16 + n`, SPI2 TX 28, SPI2 RX 29, LP1 33 | `TRGS_SPORT0_A_DMA`, `TRGS_SPORT0_B_DMA`, `TRGS_SPI2_TXDMA`, `TRGS_SPI2_RXDMA`, `TRGS_LP1_DMA` | 16, 17, 28, 29, 33 | VERIFIED (SPORT1..3 slave ids not read) |
| SEC source ids: SPORT0 A 60, B 62, SPORT1 A 64, SPORT2 A 90, SPORT3 B 96, SPI2 TX 68, RX 69, LP1 79 | `*_IRQn = ADI_INTR_BASE + n` | same | VERIFIED (the other SPORT ids not read) |
| SPI2 `CTL = 0x6510` | `BITP_SPI_CTL_*`, `ENUM_SPI_CTL_SIZE32 = 0x400`, `ENUM_SPI_CTL_FLOW_EN = 0x2000`, `ENUM_SPI_CTL_FLOW_TX = 0x4000` | slave (`MSTR` 0), 32-bit, `EMISO` (`0x100`), `CPHA` (`0x10`), flow control on TX, `EN` 0 | VERIFIED (decode) |
| SPI2 `RXCTL = 0x10`, `TXCTL = 0x110`, `STAT.RFE` | `BITP_SPI_RXCTL_RDR 4` (`RDR_NE`), `BITP_SPI_TXCTL_TDR 4` (`TDR_NF`), `BITP_SPI_TXCTL_TDU 8`, `BITP_SPI_STAT_RFE 22` | | VERIFIED (bits); TXCTL bit 8 meaning not read |
| DMA descriptor words `[next, ADDRSTART, CFG, XCNT, XMOD, YCNT, YMOD]`, `1 + NDSIZE` words | `ADI_DMA_TypeDef`: registers at `+0x00..+0x18` in that order | | ASSUMED: the header gives the register order, not the in-memory descriptor format (hardware reference, not installed) |
| SPI2 behaviour (ARM master as a queue, `TFIFO` order, `STAT` bits shown) | none | | ASSUMED (not in the header, the simulator has no model) |
| SEC `CSIDn`/`END` semantics, DMA completion timing | none | | ASSUMED (needs silicon or an ARM-side trace) |

## Implications

- No model change: every address and id in `sc57x.rs` already matched; the comments now say so, and `spi2.rs` records the decode of `CTL`, `RXCTL` and `STAT`.
- What stays ASSUMED is behaviour (timing, FIFO rules, descriptor memory format), which the headers do not describe and the CCES simulator cannot measure (`sharc-chip-identity.md` section 6).

## Follow-ups

- The in-memory descriptor format needs the ADSP-2157x hardware reference manual (not in the CCES install: `Docs/` holds release notes and guides only).
- Read the remaining SPORT1..3 slave ids and SEC ids if a model starts to use them.
