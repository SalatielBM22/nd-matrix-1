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

## ADSP-21489 simulator (`simzpls.dll`)

Source: module list of the `TpsdkServer` process before and after `Connect`, plus a read-only printable-string scan of `System/simzpls.dll`, `procsharc.dll`, `emucoresharc11.dll`. **Owner's machine only, not reproducible from the repo** (vendor files are not committed; D20/D128); only derived facts are recorded. Stall behaviour confirmed by the probes of [sharc-stall-probes](sharc-stall-probes.md).

`TpsdkServer` loads, for the target `('ADSP-214xx Family Simulator', 'ADSP-214xx Simulator', 'ADSP-21489')`, from `System/`: `Sim10x.dll`, `simzpls.dll`, `procsharc.dll`, `emucoresharc11.dll`, `emutarget.dll`, `cftarget.dll`, `ADspCommon.dll`, `Symman.dll`, `edg_decode.dll`, `libelf.dll`, `slad.dll` (module list of the process before and after `Connect`). `procsharc.dll` names `ADSP-21489`; **`simzpls.dll` (2.4 MB) is the 214xx simulator**: its labels name `ADSP-214xx Family Simulator`, SPORT0A..7B with per-channel input files, SPI boot loaders and DMA, the FFT accelerator and `MtmDma` (memory-to-memory DMA), IOP register DMA targets and the pipeline phases (Fetch, PreDecode, Decode, Address, Execute) with these stall rules, which the probes confirm: fetch stalls on a 1, 2 or 4 instruction `DO` and on a `PMDA` (PM data access, "PM data fetch conflict"); stall after a write to MODE1; stall nop when a multi-cycle memory access follows; nop override in the delay slot of a non-delayed branch; short loop buffer for loops of 4 or fewer instructions; loop abort and loopback overrides; "External bus conflict"; instruction cache fetch. The earlier scan hits in `Sim10x.dll` and `cyclesim10x2.dll` are Blackfin-family and SHARC+ (`sharcxi`) labels. No DAI, SRU, PCG or PLL labels appear in `simzpls.dll`, but the register groups include all of them (49 groups: DPI/DAI routing and pins, SPORT control and multichannel, SRC, PCG, UART, TWI, SPI, GP timers, PWM, external port SDRAM, power management `PMCTL`, FFT/FIR/IIR accelerators, cache registers).

## ADSP-21573 functional simulator

Source: one interactive `TpsdkServer` run on 2026-11-30 (owner's machine only); now superseded by the committed, reproducible probe `docs/research/sharc-seq/periph_probe.py` (P1 to P6 and P8, [sharc-periph-probes-21573](sharc-periph-probes-21573.md)). The module list and register groups come from `chipfactory.xml` and the target's group listing.

Target `('ChipFactory Simulator', 'ADSP-21573 Functional-Sim', 'ADSP-21573')` connects and runs core programs headless (`cc21k -proc ADSP-21573`, label `probe.`, **2 s start-up**, no 140 s C-runtime wait). It loads `sharcxi-iss-core-lib`, `-l1c`, `-shbtb`, `-l2ctl`, `-l3ctl`, `-memory`, `-dbg` and `soc-fs-{cdu,cgu,dde,ddr3,ddrphy,dpm,rcu2_3_2,sec,smc,smpu,spu,timer,tru,twi,wdt}-lib`. Register groups (42): CDU0, CGU0, CGU1, CMMR (`SYSCTL`), DMA8, DMA9, DMA18, DMA19, DMA39, DMA40, DMA43, DMA44 (MDMA and peripheral channels), DMC0, DPM0, RCU0, SEC0, SMC0, SMPU0, 2, 3, 9, SPU0, TIMER0, TRU0, TWI0..2, WDOG0 and the core groups. **No SPORT, SPI, UART, PADS or DAI group.** `FEATURE_PIPELINE` and trace are false (functional model, no stall causes); `EMUCLK` is a core counter.

Reset values read: `RCU0_MSG 0`, `RCU0_CRSTAT 3`, `RCU0_STAT 0x21`, `CGU0_STAT 5`, `CGU0_CTL 0x1000`, `CGU0_DIV 0x04084844`, `SPU0_CTL 0xAD`, `WDOG0_CTL 0xAD0`, `DPM0_STAT 1`, `DMA8_STAT 0x6000`, `SEC0_*` 0.

Probes of [sharc-chip-identity](sharc-chip-identity.md) that this target can run (core program in the `docs/research/sharc-seq/` style, `cc21k -proc ADSP-21573`; run once for P2, P4 and P8, see Source above):

| Probe | Runs here? | Result of the run |
|---|---|---|
| P1 L2 | yes (also on the 21571) | MDMA test below read and wrote L2 at `0x20004000` and `0x20008000` |
| P2 SEC | **yes** | `SEC0_GCTL = 1`, `CCTL1 = 1`, `SCTL69 = 0x01000005` (CTG 1, SEN, IEN), `RAISE = 69`: `CSTAT1 = 0x200` (ACTV), `CPND1 = 0x45` (SID 69, prio 0), `CSID1 = 0x45` on **both** reads (a read does not clear it), `SSTAT69 = 0x200` (ACT), `IRPTL = 0x8000`; after `SEC0_END = 69`: `CSTAT1 = 0` but `CSID1` still reads `0x45`. Functional model, not silicon: the model's `CSID` is "latched". |
| P3 END | yes | as above |
| P4 MDMA descriptor/register mode | **yes** | register-mode copy DMA8 (source) to DMA9 (dest), 8 bytes, `XMOD 4`, `CFG 0x221`/`0x223`: destination words `0xA5A5A5A5`, `0x5A5A5A5A` arrived within 16 nops; `DMA8_STAT`/`DMA9_STAT` read `0x6000` (idle, no IRQDONE with `CFG.INT = 0`) |
| P5 2D | yes | run 2026-12-01, [sharc-periph-probes-21573](sharc-periph-probes-21573.md): words 0, 40, 1, 41, 2, 42 (`YMOD` from the last element) |
| P6 peek-port / TRU | yes | run 2026-12-01: a `TWAIT` unit is released by `TRU0_MTR` and by a `TRIG` source ([sharc-periph-probes-21573](sharc-periph-probes-21573.md)) |
| P7 SPI2 | yes | run 2026-12-04: no SPI module, the window reads a constant 1 and ignores writes ([sharc-periph-probes-21573](sharc-periph-probes-21573.md)); no oracle value |
| P8 reset values | **yes** | values above (the 21571 returned "Unimplemented MMR") |
| Timer | partly | `TIMER0_RUN` reads back 1; `TMR0_CNT` read 1 after 12 nops, so the counter does not run per core cycle |
| SPORT, DAI audio DMA, UART | no | no model |

## Implications

* The 25 stall categories are a checklist for the cycle model gap measured in [sharc-cycle-costs](sharc-cycle-costs.md) (branch, loop and PM read costs): every category is a cycle effect the model either has or lacks. All 25 were probed in [sharc-stall-probes](sharc-stall-probes.md): 13 raise a pipeline stall event, 9 show a cost without one, 3 cannot be reached.
* `STALLCNTR` and the "Cycle Counter Registers" group do not reach `TpsdkServer`: no stall counter register is exposed, only `EMUCLK`; the pipeline interface (event "Stall") gives per-cycle causes in single-step mode ([sharc-stall-probes](sharc-stall-probes.md)).
* The peripheral probes (P1 to P8 of [sharc-plus](sharc-plus.md)) can use the **ADSP-21573 functional simulator** for CGU, SEC, timers, WDT and the DMA engine; it loads headless (P2, P4, P8 ran). SPORT, SPI and UART have no model in any 2157x chip definition.

## Follow-ups

1. Ask `TpsdkServer` for the register groups of the 21571 target (names containing STALL, cycle, counter) and read them around one probe run.
2. One probe per stall category in `gen_cycle_probe.py`, pinning the cost in `cycle_measured.rs` (bean `ns4-f8ya`).
3. Try `('ChipFactory Simulator', 'ADSP-21573 Functional-Sim', 'ADSP-21573')` as a target in `sim_batch.py` and list its register groups (SEC, CGU, TIMER).
4. Binary disassembly was not done; the label lists above are enough to plan 1 to 3. Revisit only if a measured cost cannot be explained.
