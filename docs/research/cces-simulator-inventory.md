# CCES simulator inventory (what ships, what it models)

Checked: 2026-11-29. Sources: CCES 2.12.1 install (`System/Chipfactory/xml/*/*/chipfactory.xml`, `System/Chipfactory/module-libs/`, `System/*.dll` file names and sizes), read-only listing of printable label strings in `sharcxi-cas-lib.dll` and `sharcxi-cas-server.dll`. Nothing was disassembled, executed or copied: this file records derived facts only (D20, D128).
Question: what does the ADSP-21571 cycle-accurate simulator model, which other simulators in CCES model more, and which behaviours can still be measured before the trial ends?

## Findings

| # | Finding | Evidence |
|---|---|---|
| 1 | The 21571 cycle-accurate chip definition has **one module**: the SHARC+ core (`SHARC_XI`, library `sharcxi-cas-lib`) with clock, reset and commit channels. No peripheral, no SEC, no DMA. | `Cycle-Accurate-Sim/ADSP-21571/chipfactory.xml`: 1 `<instance>`; all 45 cycle-accurate chips have 1. This confirms why SEC/MDMA/SPI2/DMA/SPORT/CGU were not measurable there. |
| 2 | Its register definitions are those of the ADSP-SC573 (`regdefs="ADSP-SC573-registers.xml"`), memory from `ADSP-21571-memory.xml`. | same file |
| 3 | The **functional** simulators of sibling 2157x parts model peripherals: ADSP-21573 has 43 instances incl. CGU, SEC, SPU, SMPU, TRU, timers (TIMER, WDT), DMA engine (DDE), DPM, RCU, CDU, SMC, TWI, DDR3 and DDR PHY (libraries `soc-fs-*-lib`). ADSP-21569 the same without SMC. No SPORT, SPI or UART module is in either list. ADSP-21571 itself has no functional simulator. | `Functional-Sim/ADSP-21573/chipfactory.xml`, `Functional-Sim/ADSP-21569/chipfactory.xml` |
| 4 | The cycle-accurate model names these **stall categories** (labels in the core client library): ASTAT, BTB, Bubble, Compute Forward, Cond Store Load, Conditional Branch, DAG Load, DPFP, External Memory, FLAG, Float MUL Fixed, IOP Read, IOP Write, Jump Inside Loop, Jump Loop Abort, LR, MUL Input, Mode, Multi-Cycle, PC Stack Pop, RTI, SLSI Call Wait, SLSI Wait, SREG Change, SYS REG Read. The server library adds memory-side stalls (DM, PM, PS reads, write and read address FIFOs, external pipe, all stages) and a `STALLCNTR` register pair. | `sharcxi-cas-lib.dll`, `sharcxi-cas-server.dll` label strings (28 and 21 matches) |
| 5 | `sharcxi-cas-lib.dll` is a thin RPC client (260 KB, Thrift transport); the pipeline model is in `sharcxi-cas-server.dll` (2.1 MB). The functional core is a separate, small library (`sharcxi-iss-core-lib.dll`, 225 KB) with no stall labels. | file sizes, label counts |

## Implications

* The 25 stall categories are a checklist for the cycle model gap measured in [sharc-cycle-costs](sharc-cycle-costs.md) (branch, loop and PM read costs): every category is a cycle effect the model either has or lacks. Our probes so far touched about 6 of them (Conditional Branch, Jump Inside Loop, Jump Loop Abort, PC Stack Pop, RTI via interrupt entry, DAG/PM read).
* `STALLCNTR` and the "Cycle Counter Registers" group suggest the simulator can report stall cycles per category itself; if `TpsdkServer` exposes them, one run gives the cause of each extra cycle instead of inferring it from totals.
* The peripheral probes (P1 to P8 of [sharc-plus](sharc-plus.md)) can use the **ADSP-21573 functional simulator** for CGU, SEC, timers, WDT and the DMA engine, if its target can be loaded headless. SPORT, SPI and UART have no model in any 2157x chip definition.

## Follow-ups

1. Ask `TpsdkServer` for the register groups of the 21571 target (names containing STALL, cycle, counter) and read them around one probe run.
2. One probe per stall category in `gen_cycle_probe.py`, pinning the cost in `cycle_measured.rs` (bean `ns4-f8ya`).
3. Try `('ChipFactory Simulator', 'ADSP-21573 Functional-Sim', 'ADSP-21573')` as a target in `sim_batch.py` and list its register groups (SEC, CGU, TIMER).
4. Binary disassembly was not done; the label lists above are enough to plan 1 to 3. Revisit only if a measured cost cannot be explained.
