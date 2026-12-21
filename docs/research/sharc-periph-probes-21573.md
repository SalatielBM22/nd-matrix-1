# ADSP-21573 functional simulator: peripheral probes P1 to P8, reproducible

Checked: 2026-12-04 (P7 added; P1 to P6 and P8 from 2026-12-01 are unchanged in the new dump).
Sources: CCES 2.12.1 `ADSP-21573 Functional-Sim` through `TpsdkServer`, `docs/research/sharc-seq/gen_periph_probe.py` (the core program), `periph_probe.py` (build, run, print; `--save` rewrites the dump), `periph_measured.txt` and `periph_names.json` (333 words, derived numbers only), register addresses and TRU ids read from the CCES 2.12.1 `ADSP_21573*.h` headers for confirmation only (nothing copied, D20, D128). Run: `python docs/research/sharc-seq/periph_probe.py` (about 2 s). Checks: `tools/tests/test_periph_probe.py`, `crates/nord-sharc/src/core/periph/{sec,dma}.rs`.
Question: what do SEC0, MDMA (register mode, 2D, TWAIT), TRU, L2 and the reset values do on the one simulator that models peripherals, and does `crates/nord-sharc/src/core/periph/` agree?

**Caveat for every row:** this is a functional model of the ADSP-21573, a sibling chip, not the ADSP-21571 silicon. Results are EMPIRICAL (sibling chip functional model), never VERIFIED for the 21571. `sim_run.py` gained `--target 21573` (memory type 5).

## Probes run and not run

| Probe | Ran | Result (derived numbers) |
|---|---|---|
| P1 L2 | yes | Core word writes to `0x20004000`, `0x20008000`, `0x200FFFFC` read back exactly; never-written `0x20008100` reads 0 (the debugger's `0xEE` fill is a view artefact). A write of `0x0BADBEEF` to `0x20100000` reads back `0x0BADF00D`: neither the data nor 0, so the address above L2 is unmapped garbage. |
| P2 SEC raise | yes | `GCTL = 1`, `CCTL1 = 1`, `SCTL69 = 0x01000005`, `RAISE = 69`: `CSTAT1 = 0x200`, `CPND1 = 0x45`, `CSID1 = 0x45` on both reads (a read does not clear it), `SSTAT69 = 0x200`, `IRPTL` 0 then `0x8000`. Sources 70 (priority 0) and 71 (priority 1, `SCTL` bits 15:8) raised 71 first, 70 second: `CPND1 = 0x147`, `CSID1 = 0x47` (71 first, the higher priority), after `END = 71` `CSID1 = 0x46`. A source with `IEN` but no `SEN` raised: `SSTAT72 = 0x100` only, `CPND1`, `CSID1`, `CSTAT1` unchanged (it does not pend towards the core). |
| P3 END | yes | After `END = 69`, `CSTAT1 = 0` and `SSTAT69 = 0` but `CPND1` and `CSID1` still read `0x45`; after the last `END` they read `0x46` (the last id). **Artefact of the functional model** (a latched register), not silicon behaviour; the Rust `CSID` returning 0 when nothing is pending is kept. |
| P4 MDMA register mode | yes | DMA8 (source) and DMA9 (destination), 2 words, `CFG = 0x221` / `0x223`: copy done, `ADDR_CUR` = start + 8, `XCNT_CUR` 0, `STAT = 0x6000` (idle, no `IRQDONE` without `CFG.INT`), `CFG` keeps `EN` (reads `0x221`). With `INT = 1`: `STAT = 0x6001` on both, write-1-clear gives `0x6000`. |
| P5 2D | yes | X = 2, `XMOD = 0xA0`, Y = 3, `YMOD = -0x9C`: destination words 0, 40, 1, 41, 2, 42 are written (the row end moves by `YMOD` from the last element). X = 2, `XMOD = 4`, `YMOD = 0x1C`: words 0, 1, 8, 9, 16, 17. Same as the model. |
| P6 TRU | yes | `TRU0_SSR87` (slave MDMA0 destination) reads back what was written (48, master MDMA0 source), `TRU0_GCTL` reads back 1. A destination with `TWAIT` copies nothing (`dst0` 0, `STAT 0x6000`) until `TRU0_MTR = 48` is written (then it copies); a source with `TRIG` releases it the same way (the simulator prints "TRU: Triggered slave 87"). |
| P7 SPI2 | yes (2026-12-04) | No SPI module (`chipfactory.xml`), but the address window answers without a fault. Reads at `0x31044000 + {04, 08, 0C, 10, 14, 18, 1C, 20, 24, 28, 30, 40, 50, 58, 60}` return a constant `1` at reset, after the ORG Core1 init writes (`CTL 0x6510`, `RXCTL 0x10`, `TXCTL 0x110`, `RWC/RWCR 1`, `TWC/TWCR 3`), after `CTL = 0x6511`, after two `TFIFO` writes and after a write-1-clear of `STAT`; a write of `0x5A5A5A5A` to `RWC` reads back `1`. Offsets `0x00`, `0x2C`, `0x7C`, `0xFC` and `0x100` read 0. SPI1 (`0x31043000`) and SPI0 (`0x31042000`) read 0 everywhere and ignore writes (`CTL = 0x6510` reads 0). No state, no FIFO, no `STAT.RFE` (bit 22 reads 0). |
| P8 reset values | yes | `RCU0_CTL 0x700`, `STAT 0x21`, `CRCTL 2`, `CRSTAT 3`, `MSG 0`; `CGU0_CTL 0x1000`, `PLLCTL 0`, `STAT 5`, `DIV 0x04084844`; all `SEC0` registers 0; `TRU0_SSR0`, `SSR87`, `GCTL` 0; `DMA8_STAT`, `DMA9_STAT` `0x6000`, `CFG` 0; `IRPTL` 0. |

## Update 2026-12-21: descriptor lists (P4c) and peek-port timing (P6b)

Checked: 2026-12-21. Sources: `gen_periph_probe.py` `p4c` / `p6b`, the regenerated `periph_measured.txt`, run `uv run python docs/research/sharc-seq/periph_probe.py --save` (about 25 s, 32-bit Python 3.6 and `cc21k` from CCES 2.12.1 at `C:/Analog Devices/CrossCore Embedded Studio 2.12.1`; the ADSP-21571 simulator has no peripheral model, so the 21573 stays the only target). EMPIRICAL (sibling chip).

| Probe | Result |
|---|---|
| P4c single descriptor, `NDSIZE` 3, FLOW 0 | unit runs: dst words 0 and 1 copied, `ADDR_CUR` start + 8, `CFG` keeps `EN` (`0x221` / `0x223`), `DSCPTR_CUR` = descriptor + `0x10`; with `INT` in the descriptor `STAT` = `0x6001` |
| P4c fetch size (read from the chained variants: `NDSIZE` 2 and 4 were run only chained, `single` only at `NDSIZE` 3; the fetch happens before the unit that does not run, so `DSCPTR_CUR` and `XMOD` are valid) | `DSCPTR_CUR` = descriptor + `4 (1 + NDSIZE)` for `NDSIZE` 2, 3, 4; the poison fifth word reaches `XMOD` (8) only at `NDSIZE` 4, so a descriptor is `1 + NDSIZE` words, `next` first (matches `dma.rs`) |
| P4c chained (descriptor CFG carries the list flow) | the fetched unit does not run (`ADDR_CUR`, `XCNT_CUR` unchanged, `NDSIZE` 2 sets `STAT` `0x6201`): not understood, treated as a simulator limitation, not copied |
| P6b peek-port analogue | `TWAIT` in the fetched descriptor is ignored (the unit already copied the old `ADDRSTART` word), and the RX unit did not overwrite the slot, so fetch-before-trigger timing is **not measured**; the model rule stays ASSUMED |

Implications: the descriptor word count is EMPIRICAL; the peek-port timing, chained list flow and SPI2 stay ASSUMED, silicon or the ARM trace needed. Follow-ups: find why MDMA1 with `TWAIT` descriptors and RX into L2 descriptor memory behave this way (maybe the L2 address window above `0x2000A000`).

## Comparison with the model

| Item | Model before | Simulator | Now |
|---|---|---|---|
| SEC order of pending sources | lowest id first | highest `SCTL` priority first, lowest id among equals | **fixed** in `sec.rs` (`take_pending`), EMPIRICAL, test `csid_hands_out_the_higher_priority_source_first` fails without it; an unwritten `SCTL` keeps priority 0, so the old order holds for every flow that never writes priorities |
| SEC `CSID` after the last `END` | 0 | latched last id | model kept (artefact) |
| SEC `CSTAT1`, `CPND1`, `SSTAT`, disabled sources | not modelled (read 0 / plain registers) | as above | left; the firmware only reads `CSID1` and writes `END` |
| 2D address rule | `YMOD` from the last element | same | tag changed from ASSUMED to EMPIRICAL (`dma.rs`) |
| `TWAIT` released by a TRU trigger | yes | yes | consistent |
| `TRU0_MTR` software trigger | not modelled | releases a `TWAIT` unit | not changed (no firmware use known) |
| DMA `STAT` idle value | 0 | `0x6000` (width fields) | not changed: static per-channel width bits of a sibling chip |
| `CFG.EN` after a `FLOW = 0` unit | cleared by the model | stays set | not changed: MDMA is not modelled |
| SPI2 registers | store, read back; `STAT` reports `RFE` while the RX queue is empty | constant `1` at the register offsets, writes ignored, `STAT.RFE` 0 | **model kept**: a read-only constant looks like a stub of the sibling simulator, not an SPI model, so it says nothing about the 21571 silicon; the model's read-back is what a register file does. Open measurement for silicon |
| L2 range | `0x20000000..0x200FFFFF` | same; garbage above | consistent |

## Implications

* SPI2 on the 21573 functional simulator: do not use it as an oracle; its constant `1` must not be copied into the model.
* `periph/sec.rs` orders pending sources by priority; no other peripheral model changed.
* The reset values above are the ones to script for `--dev`; the model's reset values for RCU0 and CGU0 are still 0 (not changed here).

## Follow-ups

* P7 ran, but the simulator has no SPI2 behaviour to compare (stub window); the SPI2 slave semantics (`STAT`, FIFO, flow control) stay `ASSUMED` in `spi2.rs` until silicon or the ARM-side trace. Recorded as measured; no model change.
* `TRU0_MTR`, SEC `CSTAT`/`CPND`/`SSTAT` and the disabled-source rule are cheap to add if a firmware path reads them.
* A descriptor-list MDMA run (`NDSIZE`, `FLOW = 4`) and the descriptor-fetch-timing probe (request N versus N-1, `sharc-chip-identity` P6) need descriptor memory in L2; not run.
