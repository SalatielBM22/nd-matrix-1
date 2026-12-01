# CGU, RCU, TRU, LP1, SPORT-DMA and L2 constants checked against the CCES headers

- **Checked:** 2026-12-01
- **Sources (local, not committed: licence, D20, D128):** CCES 2.12.1 `SHARC/include/sys/ADSP_21571.h` (`REG_*`, `BITP_*`, `BITM_*`, `TRGM_*`, `TRGS_*`), `ADSP_21571_device.h` (`ADI_*_BASE`, `*_IRQn`), `SHARC/ldf/ADSP-21571.ldf` (`mem_L2*` segments); the model sources `crates/nord-sharc/src/core/periph/{sc57x,l2}.rs`, `runner/live_presets.rs`, `audio_clock.rs`. Tool: `python tools/check_cces_blocks.py` (tests: `tools/tests/test_check_cces_blocks.py`). Bean `ns4-9dsz`.
- **Question:** [periph-header-check](periph-header-check.md) (PR #750) covered SEC, SPI2 and DMA. Which constants of the other blocks the FX, PNO and ORG images touch (CGU, RCU, TRU, LP1, L2, the SPORT DMA channels) agree with the headers?

## Result

`python tools/check_cces_blocks.py` reads the constants out of the Rust sources and the headers and compares them: **71 checks, 0 differences**. A wrong model value is reported (the unit tests mutate nine of them).

| Item (model) | Header symbol | Value | Status |
|---|---|---|---|
| TRU base `0x3108A000`, SSR words at `+4n`, last `SSR123` at `0x1EC`; the model stores 256 words in a `0x400` window (covers all 124) | `ADI_TRU0_BASE`, `REG_TRU0_SSR0`, `REG_TRU0_SSR123` | same | VERIFIED. `TRU0_MTR` (`0x7E0`) and `TRU0_GCTL` (`0x7F4`) lie outside the window and go to the generic store |
| LP1 `0x30FFE100` | `ADI_LP1_BASE` | same | VERIFIED |
| SPORT0..3 A/B DMA `DMA0..7`: base `0x31022000 + 0x80n`, TRU master `20 + n`, slave `16 + n`, SEC id 60, 62, 64, 66, 90, 92, 94, 96 | `ADI_DMAn_BASE`, `TRGM_SPORTp_x_DMA`, `TRGS_SPORTp_x_DMA`, `SPORTp_x_DMA_IRQn` | all 8 channels | VERIFIED (closes the "SPORT1..3 ids not read" follow-up of #750) |
| SPI2 TX/RX and LP1 DMA: base, master, slave, SEC id | `ADI_DMA26/27/36_BASE`, `TRGM_*`, `TRGS_*`, `*_IRQn` | as #750 | VERIFIED (re-checked mechanically) |
| `CGU0_CTL` `0x3108D000`, `MSEL` = `CTL[14:8]` (mask `0x7F00`), `DF` = bit 0; firmware value `0x1400` gives `MSEL = 20`, `DF = 0` | `REG_CGU0_CTL`, `BITP/BITM_CGU_CTL_MSEL`, `BITP/BITM_CGU_CTL_DF` | `20` = `CGU_MSEL_2157X` | VERIFIED, so the "field layout ASSUMED" of `audio_clock.rs`, `audio-clock.md` and `dsp-frame-rate.md` is settled. `CLKIN` stays ASSUMED |
| `CGU0_DIV` `0x3108D00C`, firmware value `0x4241`: `CSEL` [4:0] = 1, `S0SEL` [7:5] = 2, `SYSSEL` [12:8] = 2, `S1SEL` [15:13] = 2, `DSEL` and `OSEL` 0, `UPDT`, `ALGN`, `LOCK` clear | `BITP/BITM_CGU_DIV_*` | | VERIFIED (field layout and decode). Not settled: that the fields divide the VCO as `VCO / CSEL`, `SYSCLK / S0SEL` (the headers name the fields "Divisor" only) |
| `CGU0_STAT` `0x3108D008` preset 5 | `REG_CGU0_STAT`, `BITP_CGU_STAT_PLLEN 0`, `BITP_CGU_STAT_PLOCK 2` | `5` | VERIFIED |
| `RCU0_MSG` `0x3108C06C` preset `0x400`; `RCU0_CRSTAT` `0x3108C00C` preset 4; `RCU0_CRCTL.CR2` = `CRSTAT.CR2` = bit 2 | `REG_RCU0_MSG`, `BITP_RCU_MSG_C2IDLE 10`, `REG_RCU0_CRSTAT`, `BITP_RCU_CRSTAT_CR2 2`, `BITP_RCU_CRCTL_CR2 2` | | VERIFIED (addresses, bits, preset values; that the live chip reads them back so is not testable here) |
| L2 `0x20000000`, 1 MiB | `SHARC/ldf/ADSP-21571.ldf`: eight `mem_L2*` segments, contiguous `0x20000000..0x200FFFFF` | `0x100000` | VERIFIED. The loader's last segment `0x200FDFFC..` is the boot code's working space (ldf comment); the model treats L2 as flat RAM, which is harmless unless a firmware stores there |
| TRU `SSRn` holds the id of the master that fires slave `n` (`tru[slave] == master`) | `BITP_TRU_SSR_SSR 0` ("Slave Select") | | ASSUMED: the header names the field, not the encoding; matches the TRGS/TRGM numbering in all 12 channels |

## Implications

- No model value changes: all addresses, ids, bits and presets already matched. Comments in `audio_clock.rs` and `l2.rs` now cite the check; `audio-clock.md` rows for `CGU0_CTL` and `CGU0_DIV` move from "field layout ASSUMED" to VERIFIED.
- The remaining ASSUMED items are behaviour (clock dividers' meaning, TRU encoding, DMA descriptor memory format, peer-core words), which the headers do not describe.
- `tools/check_cces_blocks.py` runs in `pytest` when CCES is installed and is a no-op otherwise, so CI without CCES stays green.

## Follow-ups

- The hardware reference manual (not in the CCES install) would settle the `CGU0_DIV` divider semantics, the TRU slave-select encoding and the descriptor format.
- Peripheral timing is not measurable on the simulator and is out of scope.
