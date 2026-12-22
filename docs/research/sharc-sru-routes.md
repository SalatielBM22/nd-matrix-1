# SRU / DAI / DPI signal routing of the SY1SY2 and SMP images, named with the CCES tables

- **Checked:** 2026-11-30
- **Sources (local, not committed: licence, D20, D128):** CCES 2.12.1 `SHARC/include/sru21489.h` (input group, register and shift; source codes per group), `SHARC/include/def21489.h` (register addresses, `SPCTL` bits), `System/SourceGenerators/SRU/ADSP-21489-sru.xml` (the same group tables, cross-check); the SY1SY2 and SMP images of OS v1.66 (`target/DSP/dsp_image_3_SY1SY2.bin`, `dsp_image_4_SMP.bin`, flat SRAM via `tools/ns4_dsp_raw.py`); the model `sharc-run` with `--watch`. Tool: `tools/check_cces_sru.py` (`tools/tests/test_check_cces_sru.py`). Bean `ns4-qpol`.
- **Question:** What do the SRU register writes of the two ADSP-21489 images route (SPORT to pins, clocks, frame syncs, flags), and does any of it contradict what the model or the docs assume?

## 1. Result in one table

| Question | Answer | Tag |
|---|---|---|
| Are the header and the XML the same tables? | Yes. 239 routable inputs, 9 group tables (DAI A..F, DPI A2/B2/C2). 0 signals with different codes. One-sided names only: the header has `DIR_LRCLK_FB_O`, `DIR_LRCLK_REF_O` (codes 79, 78) and 12 PWM codes in B2 plus 12 PWM-enable codes in C2 that the XML lacks; the XML has the inputs `DIT_EXT_SYNC` and `PDAP_DATA` that the header does not route; the XML spellings `MISCB<n>_O` and `DIT_BLK_START_O` equal the header's `MISC<n>_O` and `BLK_START_O` with the same codes | VERIFIED (`python tools/check_cces_sru.py --table`, exit 0) |
| What supplies the SPORT bit clock and frame sync? | A DAI **pin**, configured as an input: SY1SY2 SPORT0..3 `CLK` from pin 3 and `FS` from pin 7, SMP SPORT0 `CLK` from pin 5 and `FS` from pin 9. `PBEN` of those pins is LOW. No `SRU_CLK`/`SRU_FS` field selects a PCG source, no PCG register (`0x24C0..0x24CB`) is written, `SPCTL` has `ICLK = 0` and `IFS = 0` | VERIFIED for the start-up path (section 3) |
| SPORT data wiring | SY1SY2: six outputs, SPORT0/1/2 channels A and B, on pins 2, 5, 8 (A) and 6, 9, 4 (B); one input, SPORT3 channel B from pin 10. SMP: one output, SPORT0 channel A on pin 6 | VERIFIED (start-up path) |
| Start signal | `FLAG12_I` comes from DPI pin 13 in both images, the "FLAG12 input" that the poll loop tests (`BIT TST FLAGS 0x1000000`) | VERIFIED |
| Model contradicted? | No. The model has no SRU/DAI/PCG model for the 21489 (a search of `crates/nord-sharc` finds none), so there is no assumption to fix; OQ45 (b) is answered in part | VERIFIED (search) |

## 2. Decoding

Each input of `sru21489.h` has `X_I_GROUP`, `X_I_REG`, `X_I_SHIFT`; each group has a field mask (A `0x1f`, B `0x3f`, C `0x1f`, D `0x7f`, E `0x1f`, F `0x3f`, A2 `0x1f`, B2 `0x3f`, C2 `0x3f`) and a source-code table. A register value `v` routes input `X` from source `src` when `(v >> shift) & mask == code(src)`. Code 0 is the reset routing (pin buffer 1, or `LOW`), so a field of 0 is not listed, and a register that was never written is reported as such. Groups: A clocks (`SRU_CLK0..5`), B data (`SRU_DAT0..6`), C frame sync (`SRU_FS0..4`), D pin buffer inputs (`SRU_PIN0..4`), E miscellaneous (`SRU_EXT_MISCA/B`), F pin enables (`SRU_PBEN0..3`); DPI: A2 `SRU2_INPUT0..5`, B2 `SRU2_PIN0..2`, C2 `SRU2_PBEN0..2`.

Writes were read with `sharc-run IMAGE ENTRY 100000 --flag 12=1 --watch ADDR`, one run per address (addresses from `def21489.h`), entry `0x1C0B2D` (SY1SY2) and `0x1C11E0` (SMP). The firmware sets each field with a read-modify-write, so a register is written once per field; the value after the last write is decoded.

```bash
# flat images: python -I tools/ns4_dsp_raw.py IMAGE --sram OUT (sharc-sy1sy2-smp.md section 6)
for a in $(cat addrs.txt); do   # SRU_*, SRU2_*, PCG_*, SRCCTL*, IDP_*, SPCTL* addresses of def21489.h
  target/release/sharc-run sy.bin 0x1c0b2d 100000 --flag 12=1 --watch $a | grep ^write
done                            # same for smp.bin 0x1c11e0; put a "# NAME" line before each image
python tools/check_cces_sru.py --log sru_watch.log
```

## 3. Routes (final values)

### 3.1 DAI, SY1SY2 (number of writes in brackets)

| Register (value) | Field routes |
|---|---|
| `SRU_CLK0` `0x00010842` (4) | `SPORT0_CLK_I`, `SPORT1_CLK_I`, `SPORT2_CLK_I`, `SPORT3_CLK_I` <- `DAI_PB03_O` |
| `SRU_CLK2` `0x00050000` (1) | `IDP0_CLK_I`, `PDAP_CLK_I` <- `DAI_PB11_O` |
| `SRU_FS0` `0x000318C6` (4) | `SPORT0_FS_I` .. `SPORT3_FS_I` <- `DAI_PB07_O` |
| `SRU_FS2` `0x00058000` (1) | `IDP0_FS_I`, `PDAP_HOLD_I` <- `DAI_PB12_O` |
| `SRU_DAT1` `0x00009000` (2) | `SPORT3_DB_I` <- `DAI_PB10_O` |
| `SRU_PIN0` `0x03200A00` (2) | `DAI_PB02_I` <- `SPORT0_DA_O`; `DAI_PB04_I` <- `SPORT2_DB_O` |
| `SRU_PIN1` `0x03000A96` (3) | `DAI_PB05_I` <- `SPORT1_DA_O`; `DAI_PB06_I` <- `SPORT0_DB_O`; `DAI_PB08_I` <- `SPORT2_DA_O` |
| `SRU_PIN2` `0x00000017` (1) | `DAI_PB09_I` <- `SPORT1_DB_O` |
| `SRU_PBEN0` `0x01040040` (5) | `DAI_PBEN02_I`, `DAI_PBEN04_I`, `DAI_PBEN05_I` <- `HIGH` |
| `SRU_PBEN1` `0x00041001` (5) | `DAI_PBEN06_I`, `DAI_PBEN08_I`, `DAI_PBEN09_I` <- `HIGH` |
| `SRU_PBEN2`, `SRU_PBEN3` `0` (5 each) | all `LOW` (written, no field set) |

Never written on this path: `SRU_CLK1/3/4/5`, `SRU_DAT0/2..6`, `SRU_FS1/3/4`, `SRU_PIN3/4`, `SRU_EXT_MISCA/B`.

### 3.2 DAI, SMP

| Register (value) | Field routes |
|---|---|
| `SRU_CLK0` `0x00000004` (1) | `SPORT0_CLK_I` <- `DAI_PB05_O` |
| `SRU_CLK2` `0x00050000` (1) | `IDP0_CLK_I`, `PDAP_CLK_I` <- `DAI_PB11_O` |
| `SRU_FS0` `0x00000008` (1) | `SPORT0_FS_I` <- `DAI_PB09_O` |
| `SRU_FS2` `0x00058000` (1) | `IDP0_FS_I`, `PDAP_HOLD_I` <- `DAI_PB12_O` |
| `SRU_PIN1` `0x00000A00` (1) | `DAI_PB06_I` <- `SPORT0_DA_O` |
| `SRU_PBEN0` `0` (1), `SRU_PBEN2/3` `0` (5 each) | all `LOW` |
| `SRU_PBEN1` `0x00000001` (2) | `DAI_PBEN06_I` <- `HIGH` |

Never written on this path: `SRU_CLK1/3/4/5`, `SRU_DAT0..6` (SMP sets no data input), `SRU_FS1/3/4`, `SRU_PIN0/2/3/4`, `SRU_EXT_MISCA/B`.

### 3.3 DPI (`SRU2_*`), identical in both images

| Register (value) | Field routes |
|---|---|
| `SRU2_INPUT3` `0x1C000000` (1) | `FLAG12_I` <- `DPI_PB13_O` |
| `SRU2_PIN0` `0x00000540` (1) | `DPI_PB02_I` <- `SPI_MISO_O` |
| `SRU2_PIN1` `0x00000024` (1) | `DPI_PB06_I` <- `FLAG5_O` |
| `SRU2_PIN2` `0x00980000` (1) | `DPI_PB14_I` <- `FLAG7_O` |
| `SRU2_PBEN0` `0x00000280` (1) | `DPI_PBEN02_I` <- `SPI_MISO_PBEN_O` |
| `SRU2_PBEN1` `0x00000001` (1) | `DPI_PBEN06_I` <- `HIGH` |
| `SRU2_PBEN2` `0x00040000` (2) | `DPI_PBEN14_I` <- `HIGH` |

Never written: `SRU2_INPUT0/1/2/4/5`.

### 3.4 Cross-checks against other registers (same runs)

| Register | SY1SY2 | SMP | Reading (bits from `def21489.h`) |
|---|---|---|---|
| `SPCTL0` `0xC00` | `0x023C21F0` | `0x020C21F0` | `SPTRAN` (bit 25) 1: transmitter; `ICLK` (10) 0 and `IFS` (14) 0: clock and sync external; `FSR` (13) 1; `SLEN` 31 (32 bit); `SDEN_A`, `SCHEN_A` (18, 19) on; SY1SY2 also `SDEN_B`, `SCHEN_B` (20, 21) |
| `SPCTL1` `0xC01`, `SPCTL2` `0x400` | `0x023C21F0` each | not written | as `SPCTL0` of SY1SY2 |
| `SPCTL3` `0x401` | `0x003C21F0` | not written | `SPTRAN` 0: **receiver**, A and B DMA on |
| PCG `0x24C0..0x24CB`, SRC `0x2490..0x2492`, `DAI_IRPTL_FE/RE/PRI` | not written | not written | no precision clock generator, no sample-rate converter, no DAI pin interrupt set up |
| `IDP_CTL0` `0x24B0`, `IDP_PP_CTL` `0x24B1`, `IDP_CTL1` `0x24B2` | `0xA0`, `0x800FF000`, `0x00010101` | same | input data port set up (`IDP0` and `PDAP` clock and sync routed above); bit meanings not decoded |

The directions agree with the routes: every transmitting SPORT has its `DA`/`DB` outputs on enabled pins, and the receiving SPORT3 has no output route and its `DB` input from a pin whose enable is LOW. The A and B channel enables of `SPCTL` match the routed data pins on SY1SY2 SPORT0..2 and on SMP SPORT0 (A only).

## 4. Differences against what the docs say

| Statement | Finding |
|---|---|
| [audio-clock](audio-clock.md) s4: SMP and SY1SY2 write DAI/SRU/PCG registers "which was not decoded" | Decoded here. No PCG register is written; the SPORT clock and sync are pin inputs. OQ45 (b) is answered for the start-up path |
| [audio-clock](audio-clock.md) s4 lists the SMP writes as `0x2430`, `0x2450`, `0x2461`, `0x2478`, `0x2479` and SY1SY2 also `0x2460`, `0x2462` | Incomplete, not wrong: both images also write `SRU_CLK2` (`0x2432`), `SRU_FS2` (`0x2452`), `SRU_PBEN2/3` (`0x247A/B`) and the DPI set (`0x1C03`, `0x1C10..0x1C12`, `0x1C20..0x1C22`); SY1SY2 also `SRU_DAT1` (`0x2441`) |
| [sharc-sy1sy2-smp](sharc-sy1sy2-smp.md) s4: FLAG12 is an external start pin | Consistent: `FLAG12_I` is wired to DPI pin 13 |
| Model | No SRU/DAI/PCG model, so nothing to fix; `FLAG` pins are plain inputs set by `--flag` |

## 5. Limits

- Only the start-up path is covered (100,000 steps from the reset entry with FLAG12 high). Interrupt routines and ARM-message handlers may write the SRU later; "never written" means not written on that path.
- The final value of a register is decoded; the intermediate values are in the write counts. The program counters of the writes are not recorded here.
- Which board device drives pins 3, 7, 10 (SY1SY2) and 5, 9 (SMP), and where the six outputs go, is not in the firmware. The routes name pins of the DSP, not converters.
- `SPCTLN`, `IDP_*` bit meanings are not decoded.

## Implications

- SY1SY2 and SMP are SPORT slaves: their audio frame rate is set by whatever drives DAI pins 3 and 7 (SY1SY2) and 5 and 9 (SMP), not by a DSP register. The sample rate cannot be read from these images; OQ45 (a) and (c) stay open, (b) shrinks to "which board device".
- SY1SY2 returns audio on three transmitters (six data pins) and takes one receive channel; SMP returns one transmitter channel. A chip-to-chip wiring check (lle-assumptions-audit A04) can start from these lines.

## Follow-ups

1. Find the writes that happen later: run the ISRs and ARM-message handlers (`sharc-run --enter`) with the watch on the SRU window and diff against section 3.
2. Decode `IDP_CTL0/1`, `IDP_PP_CTL`, `SPCTLN*` with the 214xx hardware reference. The SPORT3 channel A data input is still the reset code (pin 1) while `SDEN_A` is on: check whether channel A is used. **Answered 2026-12-22:** channel A is used: its receive chain fills slots 16 to 47 of the Sample pitch table ([sy-pitch-sport3](sy-pitch-sport3.md)).
3. Board wiring (which part drives pins 3, 7, 10 and 5, 9, 11, 12): schematic or photos (OQ15, OQ45).
