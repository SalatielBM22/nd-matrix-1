# SRU/DAI model fixes found by the register replay (complements sharc-sru-routes)

- **Checked:** 2026-11-30
- **Bean:** `ns4-qpol` (epic `ns4-4f1r`). **Read first:** [sharc-sru-routes](sharc-sru-routes.md) (PR #771) names the routes from `sharc-run --watch` logs with `tools/check_cces_sru.py`. This note adds what that list could not show: a generated table inside `nord-sharc`, a replay seeded with the hardware reset values, census labels, and **one wrong assumption in the model**, which #771 reports as absent ("the model has no SRU assumption"). The fix is in s5.
- **Sources (local, never committed):** CCES 2.12.1 `System/SourceGenerators/SRU/ADSP-21489-sru.xml`, `SHARC/include/sru21489.h` and `def21489.h`; the ADSP-214xx Hardware Reference rev 1.1 (`.reference/sharc/`, text via `pdftotext`); the SY1SY2 and SMP images of OS v1.66 and v1.68 (`tools/ns4_dsp_images.py`, flat images from `tools/ns4_dsp_raw.py --sram`, see [sharc-sy1sy2-smp](sharc-sy1sy2-smp.md) s6); `sharc-run IMAGE ENTRY N --flag 12=1 --sru --census` and `sharc-live`. Code: `crates/nord-sharc/src/core/periph/{sru,sru_replay,sru_table}.rs`, `tools/sru_table.py`.
- **Question:** What do the firmware's writes to the DAI/DPI signal-routing registers connect, and does the SHARC model assume anything about that block that the writes contradict?

Tags follow `.agents/rules/provenance-in-code.md`. Values, counts and names only: no firmware bytes, no listing text (D20, D128).

## 1. Short answer

| Question | Result | Tag |
|---|---|---|
| Can the writes be named? | **Yes, every one.** SY1SY2 writes 46 SRU/SRU2 words (19 registers), SMP 26 (16 registers). Each write changes **exactly one input field** of one register (the `SRU(out, in)` macro: read, mask, or, write), except 4 and 2 re-writes that change nothing. Not one field takes a code the chip leaves undefined | VERIFIED (`sharc-run --sru`, both images) |
| Is the decode itself right? | The table is generated from the CCES XML and cross-checked against the `SRU()` macro header (register, shift, group and code of 1,004 signals, 0 disagreements) and, for all 41 registers, against the HRM register listing (address and reset value, 41 of 41) | VERIFIED (`python tools/sru_table.py`, HRM compare, s3) |
| What is wired? | SPORT0 to SPORT3 of SY1SY2 are clocked from `DAI_PB03` and framed from `DAI_PB07`, with data on pins 1 to 12 (s4). SMP uses SPORT0 only, on a different pin set (s4). **IDP channel 0 is the 8 bit parallel port (PDAP)**: clock on pin 11, hold on pin 12, data on pins 13 to 20, packing 8 to 32 bit (s5) | VERIFIED decode; board meaning ASSUMED |
| Does it fit the audio-clock note? | **Yes, and it closes the open item.** No PCG, ASRC (SRC), S/PDIF (DIT, DIR) or DAI interrupt register is written by either image, only the SRU, the SPORT, the IDP and the PLL. The bit clock and frame sync of SPORT0 to 3 arrive on pins: the board supplies them ([audio-clock](audio-clock.md) s4, "not decoded") | VERIFIED (negative, `--census`) |
| Wrong assumption in the model | **Yes, one, not changed here.** The SY1SY2 chip model writes the plain write address into `DM(0x2400)`, the first IDP DMA index register. The firmware adds `R3 = 0x80000` to it, as on SMP, so a faithful index holds the address minus `0x80000`. The default stays plain (D211, D224 keep `--index-bias 0x80000` opt-in); making the bias the default is a separate proposal for the owner (s5) | VERIFIED |
| Sample rate | Still nothing in the images sets it; unchanged ([audio-clock](audio-clock.md) s1) | VERIFIED (negative) |

### Where this note differs from sharc-sru-routes (#771)

[sharc-sru-routes](sharc-sru-routes.md) decodes the **final value** of each register read from a core whose SRU registers start at **0**, and leaves a field of 0 unlisted "because code 0 is the reset routing". On the chip the registers start at their reset values (41 of 41 equal to the HRM listing) and the `SRU()` macro keeps every field it does not set, so both the values and the zero fields differ. Compared on the same writes, SY1SY2:

| Item | #771 (zero start) | This note (reset-seeded replay) |
|---|---|---|
| `SRU_CLK0` final value | `0x00010842` | `0x25210842`; SPORT4 and SPORT5 clock keep their reset pin 19, not listed by #771 |
| `SRU_DAT1` | only `SPORT3_DB_I <- DAI_PB10_O` | also `SPORT3_DA_I`: the firmware **writes** it, from the reset pin 11 to pin 1 (`DAI_PB01_O`, field 0). #771 reads that field as untouched and lists it as an open question (its follow-up 2); the answer is that channel A is routed to pin 1 |
| `SRU2_PIN0`, `SRU2_PBEN0` | `0x00000540`, `0x00000280`, listed as `DPI_PB02_I <- SPI_MISO_O` and `DPI_PBEN02_I <- SPI_MISO_PBEN_O` as if the firmware chose them | the registers are rewritten with their **reset values** `0x18017556`, `0x0D00C28B` (both writes change no field): the SPI pins are reset routing, and `0x540`, `0x280` are only what the macro leaves when it reads 0 |
| Write order, old and new route per write | final value and write count | every write with pc, old and new route; 4 (SY1SY2) and 2 (SMP) writes change nothing |
| IDP channel 0 | clock and hold routed, "bit meanings not decoded" | `IDP_PP_CTL = 0x800FF000`: PDAP enabled, packing 8 to 32 bit, pins 13 to 20 unmasked, so IDP channel 0 is the 8 bit parallel port (s6) |
| Model | "no SRU assumption, no Rust change" | one wrong assumption, the SY1SY2 FIFO index word (s5), measured and left opt-in (flip proposed separately) |

What #771 has and this note does not: the tool that runs on arbitrary `--watch` logs and the XML/header **name** comparison of inputs (239 inputs, XML-only inputs `DIT_EXT_SYNC`, `PDAP_DATA`). The two checks overlap on the code tables; the generator here also checks register, shift and group of every input and the HRM reset values.

## 2. Method

```bash
python tools/ns4_dsp_images.py target/fw_unpacked/bank0_CODE.bin --out DSP
python tools/ns4_dsp_raw.py DSP/dsp_image_3_SY1SY2.bin --sram sy.bin
python tools/ns4_dsp_raw.py DSP/dsp_image_4_SMP.bin   --sram smp.bin
sharc-run sy.bin  0x1c0b2d 100000 --flag 12=1 --sru --sru-csv sy_sru.csv  # SY1SY2 start-up
sharc-run smp.bin 0x1c11e0 100000 --flag 12=1 --sru --sru-csv smp_sru.csv # SMP start-up
sharc-run IMAGE ... --census                   # every register outside SRAM, now with its SRU name
python tools/sru_table.py [--check]            # regenerate / verify the table from CCES
```

`--sru` seeds the 41 SRU/SRU2 registers with their **hardware reset values** before the first instruction (`Core::seed_sru_reset`), then turns on the census and prints the replay of the writes. The seeding matters: the macro reads the register and replaces one field, so what the firmware leaves behind holds the reset routing of every field it never touches. Replayed from 0 instead, an untouched field would read as code 0, `DAI_PB01_O`, which is wrong ([`Start::Zero`] is kept for that comparison only). The seeding is done before the census starts, so it is not counted as a firmware write.

Counts are start-up only (100,000 steps, until the idle loop). A static count over the whole code of both images gives the same numbers (SY1SY2 46 writes and 46 reads of 19 registers, SMP 26 and 26 of 16), so nothing outside the start-up reprograms the routing (EMPIRICAL: the immediate-address count of the listings, not a trace of all control flow).

## 3. The table and its checks

`core/periph/sru_table.rs` is generated, not typed: 41 registers (29 DAI, 12 DPI), 9 output groups (DAI A to F, DPI A to C), 1,004 signal names. `tools/sru_table.py` reads the XML (fields, bit ranges, output codes, reset values), `def21489.h` (addresses) and the macro header, and **fails** if any register, shift, group or code differs between the XML and the header. Its test `test_the_committed_table_is_what_the_cces_sources_generate` fails when the committed file is stale.

| Check | Result |
|---|---|
| XML against `sru21489.h`: register, shift and group of every input, code of every output | 0 disagreements (after mapping the header's spellings: `LOW`, `HIGH`, `MISC3_O` for `MISCB3_O`, `BLK_START_O` for `DIT_BLK_START_O`) |
| Register addresses and reset values against the HRM register listing (Appendix B, text extract) | 41 of 41 equal, independent of the CCES files |
| Every reset routing decodes to defined signals | yes (unit test) |
| Fields stay inside the register and overlap only as aliases | yes (unit test; `MISCA0_I` and `DAI_INT_28_I` are the same bits) |

## 4. What the writes connect

Names are the signals of `sru21489.h` (`SPORTn_CLK_I` is an input, `DAI_PBnn_O` the pin-buffer output). Pin numbers are DAI pins 1 to 20. Order is the order of the writes; the full list is `sru_table`-decoded by `--sru`, and the value list is the CSV the command writes (47 and 27 lines, values and counts only).

### 4.1 SY1SY2 (46 writes)

| Group | Writes | Final routing (fields that differ from reset) |
|---|---:|---|
| Pin output enables, `SRU_PBEN0..3` | 20 | 6 pins driven as outputs (`DAI_HIGH`: pins 2, 4, 5, 6, 8, 9), the other 14 (pins 1, 3, 7, 10 to 20) switched to inputs (`DAI_LOW`) |
| Pin sources, `SRU_PIN0..2` | 6 | pin 2 <- SPORT0 DA, pin 4 <- SPORT2 DB, pin 5 <- SPORT1 DA (reset), pin 6 <- SPORT0 DB, pin 8 <- SPORT2 DA, pin 9 <- SPORT1 DB; written fields: pins 2, 4, 6, 8, 9 |
| SPORT clocks, `SRU_CLK0` | 4 | SPORT1, SPORT2, SPORT3 clock <- **`DAI_PB03`** (SPORT0 already was by reset) |
| SPORT frame syncs, `SRU_FS0` | 4 | SPORT0, SPORT1, SPORT2, SPORT3 frame sync <- **`DAI_PB07`** |
| SPORT data, `SRU_DAT1` | 2 | SPORT3 DA <- `DAI_PB01`, SPORT3 DB <- `DAI_PB10` |
| IDP channel 0 (PDAP), `SRU_CLK2`, `SRU_FS2` | 2 | PDAP clock (`IDP0_CLK_I`) <- `DAI_PB11`, PDAP hold (`PDAP_HOLD_I`, the same bits as `IDP0_FS_I`) <- `DAI_PB12` |
| DPI, `SRU2_*` | 9 | FLAG12 input <- `DPI_PB13` <- `TIMER0` output (a loopback for the start flag); FLAG7 output on DPI pin 14 as an output; DPI pin 6 <- FLAG5 as an output; the SPI pins (MOSI, MISO, CLK, FLG0 to 3) and UART TX keep their reset routing |

Reading (ASSUMED, board wiring is not in the files): SPORT0, SPORT1 and SPORT2 transmit (`SPCTL` below) on **six serial data pins** (2 and 6, 5 and 9, 8 and 4), SPORT3 receives on pins 1 and 10, and all four are clocked and framed by **one bit clock (pin 3) and one frame sync (pin 7)**, both inputs of the chip, so an external master (a converter or a clock chip) drives them. Pins 11 to 20 are all inputs: they are the **parallel port of IDP channel 0** (s5), not serial pins.

### 4.2 SMP (26 writes)

| Group | Writes | Final routing |
|---|---:|---|
| Pin output enables, `SRU_PBEN0..3` | 18 | pin 6 driven as the one output; pins 5 and 9 (the SPORT0 clock and frame sync inputs) and 11 to 20 inputs, the rest as reset |
| SPORT clock, frame sync, pin source | 3 | SPORT0 clock <- `DAI_PB05`, SPORT0 frame sync <- `DAI_PB09`, pin 6 <- SPORT0 DA |
| IDP channel 0 (PDAP) | 2 | PDAP clock <- `DAI_PB11`, PDAP hold <- `DAI_PB12` (the same pair as SY1SY2) |
| DPI | 9 | identical to SY1SY2 |

SMP programs **one** SPORT, with clock in on pin 5, frame sync in on pin 9 and one data line out on pin 6, where SY1SY2 programs four SPORTs on pins 3 and 7 with six data lines out. The two images do not share pins for the SPORT clock and sync (SMP 5 and 9, SY1SY2 3 and 7): they sit on different chips with different board wiring (ASSUMED, as the board is not in the files).

### 4.3 What no write touches (VERIFIED, negative)

The census of both start-ups lists no access to `PCG_*` (`0x24C0..0x24CB`), `SRCCTL`, `SRCMUTE`, `SRCRAT` (`0x2490..0x2499`), `DITCTL`, `DIRCTL` (`0x24A0`, `0x24A8`), `DAI_IRPTL`, `DAI_IMASK` (`0x2480..0x2489`). So the images use no precision clock generator, no sample-rate converter and no S/PDIF block, and clear no DAI interrupt. The only DAI peripherals programmed are SPORT (`SPCTLn`, `SPMCTLn`), IDP (`IDP_CTL0`, `IDP_CTL1`, `IDP_PP_CTL`, the DMA registers) and the pin routing above.

## 5. What it corrects in the model

| Item | Before | Now | Tag |
|---|---|---|---|
| `DM(0x2400)` is `IDP_DMA_I0`, the index register of IDP DMA channel 0 (`def21489.h`), an 18 bit register based on the internal memory offset `0x80000` (HRM chapter 3, Table 3-2 note) | called "the external-port DMA write index" in comments and docs | named for what it is; the ring is filled by IDP DMA channel 0 in **ping-pong mode**, fed by the PDAP (`IDP_CTL1` = `0x10101`: channel 0 enable, DMA enable and ping-pong bits; `IDP_PP_CTL` = `0x800FF000`; `DM(0x2408)`, `DM(0x2418)` the two index words, `DM(0x2428)` the ping-pong count `0x140` = 320, `DM(0x2410)` the modify 1) | VERIFIED (register names and values); role in the product ASSUMED |
| `R3` in the FIFO consumer | `R3 = 0x80000` (SMP model, D199) | the SY1SY2 start-up sets `R3 = 0x80000` too (2 of 2 snapshots here, 256 of 256 in [smp-interrupt-rate](smp-interrupt-rate.md) s4) | VERIFIED |
| `SyModel::new` (SY1SY2) wrote the plain address into `DM(0x2400)` | `index_bias 0`, opt-in `--index-bias 0x80000` (D211) | **unchanged** (D211, D224 keep the default plain); the run below measures the difference, and flipping the default is a separate proposal | VERIFIED (run below) |
| Booting an SY1SY2 or SMP chip | the SRU registers read 0 | the SRU and SRU2 registers hold their **reset values** (`boot_core` for the `sy` and `smp` presets, both chips; ORG and PNO are ADSP-2157x and are not seeded) | VERIFIED (HRM listing, 41 of 41) |

Run, `sharc-live --sy` with two FIFO pairs and `--probe 0x1c062c` (the entry of the pair consumer):

| Index word | Consumer steps per pass | First snapshot `R0` (pairs) | Second snapshot `I0` |
|---|---:|---|---|
| plain address (default) | 9,482 | `0x40` = capped at 64: the whole ring is replayed | `0x930C6`, 64 pairs on |
| address minus `0x80000` (`--index-bias 0x80000`) | 8,471 | `2` pairs, then `0` | `0x9304A`, 2 pairs on |

The plain address makes the ISR see 64 new pairs in every interrupt (the cap word `DM(0x92180) = 0x40`), the stale replay of D199 on the other chip. This does not change the ARM stream ([sy-fifo-bias-census-rerun](sy-fifo-bias-census-rerun.md): 300 messages in both runs, no write to the pitch window): it changes what the DSP model does with the pairs, so every earlier "SY census" number that counted consumer steps ran on the replaying model (the earlier notes said so). Whether the faithful model becomes the default is left to a separate proposal, because D211 and D224 decided to keep the default plain.

What was **not** changed: the SY1SY2 default (plain, opt-in `--index-bias 0x80000`), the SMP default (already biased), the ORG, PNO and FX chips, the pass model, the FIFO cap words.

### Effect on the pinned digests

The golden digests of the `idle` scenario (all chips, 400 ticks, the images of OS v1.66 built locally) are **byte identical before and after** (`lle_golden --write`, base against branch, `fc` of the pin files: no difference, including the `state` digest). The SY and SMP key scenarios are PENDING upstream (PR 728), so they were not compared. The full `nord-sharc` and `nord-lle` suites pass (1,478 and 145 tests plus the integration tests).

## 6. Control words next to the routing (VERIFIED decode, role ASSUMED)

Values the same start-ups write, decoded by the CCES bit names (`def21489.h`), for the next note on the converters:

| Register | Value | Meaning |
|---|---|---|
| `SPCTL0`, `SPCTL1`, `SPCTL2` (SY1SY2) | `0x023C21F0` | transmit (`SPTRAN`), 32 bit words (`SLEN32`), frame sync required (`FSR`), DMA and chaining on both channels, A and B (`SDEN`, `SCHEN`); `ICLK` and `IFS` clear (external clock and sync, agrees with s4) |
| `SPCTL3` (SY1SY2) | `0x003C21F0` | the same, **receive** (no `SPTRAN`) |
| `SPCTL0` (SMP) | `0x020C21F0` | transmit, DMA and chaining on channel A only |
| `SPMCTL0..3` | `0x00800263` (SY1SY2), `0x263` (SMP, SPORT0) | multichannel enabled, frame delay 1, **20 slots** (`NCH = 19`); SY1SY2 also channel B (`MCEB`) |
| `MT0CS0`, `MT2CS0`, `MR3CS0` | `0x000FFFFF` | the 20 slots all selected |
| `IDP_CTL0` | `0xA0` | `IDP_DMA_EN`, `IDP_EN` (global), threshold depth 0 |
| `IDP_CTL1` | `0x10101` | channel 0: enable, DMA enable, ping-pong |
| `IDP_PP_CTL` | `0x800FF000` | `IDP_PDAP_EN` (bit 31), packing 0 = **8 to 32 bit, packing by 4**, rising edge, pins 13 to 20 unmasked (`IDP_Pxx_PDAPMASK` bits 12 to 19), source the DAI pins (`IDP_PP_SELECT` clear) |

This agrees with [audio-clock](audio-clock.md) s4: 20 slots of 32 bits is 640 bit clocks per frame, 27.8 MHz at the firmware frame rate, which no DAI clock generator provides because none is programmed. The clock and sync are external, from pins 3 and 7 (SY1SY2) or 5 and 9 (SMP).

## 7. Implications

- **The converter clock is a board fact.** Both images take bit clock and frame sync from DAI pins and program no generator, so the rate is set by hardware outside the DSP images and `F = 43,402.34375 Hz` stays a firmware-side number (the ARM float), not a DSP-derived one. This closes follow-up 2 of [audio-clock](audio-clock.md) for the DSP side, and leaves its follow-up 3 (read the board) as the only way to the oscillator.
- **The SY1SY2 FIFO consumer in earlier runs replayed stale pairs.** D153 onward numbers are not invalidated by the ARM stream (it is independent), but any count taken inside the consumer is. [smp-page-refill](smp-page-refill.md) follow-up 4 and [sy-pitch-writer-static-census](sy-pitch-writer-static-census.md) lead 2 can be closed from this note.
- **SPORT3 is the only receiver in SY1SY2** (`SPTRAN` clear, data from pins 1 and 10) while SPORT0 to SPORT2 transmit; the model has no SPORT receive path for this chip. The interrupt-driven pass runs without one, but it carries the Sample pitch table from the voice cores ([sy-pitch-sport3](sy-pitch-sport3.md), 2026-12-22; modelled by `--sy-pitch-link`).
- **The ARM link is the PDAP, not a serial port.** IDP channel 0 reads 8 data bits (pins 13 to 20) on the clock of pin 11 with a hold on pin 12 and packs four bytes into each 32 bit word that the ping-pong DMA writes into the FIFO ring (`DM(0x2408)`, `DM(0x2418)`, 320 words per half). That is the DSP end of the two-word-per-message ARM transfer, and it matches the ARM's parallel EMIFA port ([arm-dsp-protocol](arm-dsp-protocol.md) s3, which lists the electrical side as open).

## Follow-ups

1. Read the board for which converter is on DAI pins 1 to 12 of each chip ([hardware-and-dac-analysis](hardware-and-dac-analysis.md)); the decode gives the pin list to look for.
2. Give the `sy` preset the IDP DMA model (`IDP_DMA_I0A`, `I0B`, `PC0`, the ping-pong count `0x140`, `IDP_PP_CTL`) instead of the harness writing the index; the register names and values are now known. Open question for it: whether the hardware raises the FIFO reset vector per half (the model assumes one reset per batch).
3. Decode the DPI writes of the ORG and PNO side (ADSP-2157x: the DAI is the SRU of that family, a different register file), not covered here.
4. Run the SY and SMP key scenarios of the golden harness once PR 728 lands, to confirm no digest moves, and again if the bias becomes the SY1SY2 default.
