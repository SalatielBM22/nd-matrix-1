# SHARC stall-category probes (21489, 21571) and the 21489 / 21573 simulator inventory

Checked: 2026-11-30. Sources: CCES 2.12.1 simulators driven through `TpsdkServer` (ADSP-21489 Simulator, ADSP-21571 Cycle-Accurate-Sim, ADSP-21573 Functional-Sim), `docs/research/sharc-seq/gen_cycle_probe.py` (`--plus` for the 21571), `cycle_*` and `cycle21_*` fixtures, read-only printable-string scan of `System/simzpls.dll`, `procsharc.dll`, `emucoresharc11.dll` (no code or bytes copied, D20/D128). Checks: `crates/nord-sharc/src/core/cycle_measured.rs`. Inventory of the 21571 files: `cces-simulator-inventory.md` (PR #764, not merged here).
Question: which cycle effects does the Rust model lack, per stall category the 21571 pipeline names, and what do the 21489 and 21573 simulators model?

## Method

* `gen_cycle_probe.py`: 54 cases (55 on the 21571, which adds two L2 accesses), each `EMUCLK` read, sequence, `EMUCLK` read; the whole case list is one subroutine called twice, so pass 2 runs the same code again (warm). Stored word = cycles + 1 (second read). Tables below show cycles without that 1.
* 21489: `sim_run.py`, 0.1 s. 21571: C-runtime start-up about 110 to 170 s, then one run; `Run(wait)` on a second restart of the loop hangs for this probe, hence the two passes inside one run.
* 21571 stall causes: `EnablePipeline` at the probe entry, then 1000 `StepAsm(0, 1)` + `GetPipelineSamples` (one sample per cycle, 11 stages F1..F4, D1, D2, M1..M4, E2, each with PC, disassembly and events). Enabling the pipeline before the program runs crashes `TpsdkServer` (segfault). Event attribution below is approximate (the cause is flagged in the fetch/decode stages, ahead of the instruction whose cycles grow).

## Findings

### 1. Stall counters

| Target | Register groups | Counter groups |
|---|---|---|
| 21571 | 12 (core only): Bus Exchange PX, Cycles Counters, Dags B/I/L/M, Data Registers PEx/PEy, Multiplier Result, Program Sequencer, Status, Timer | `Cycles Counters` = `EMUCLK`, `EMUCLK2` only. **No `STALLCNTR` register is exposed.** |
| 21489 | 49 (DAI, DPI, SPORT, SRU, PCG, SRC, UART, TWI, SPI, timers, DMA, FFT/FIR/IIR, PWM, cache, ...) | `Cycles Counters` = `EMUCLK`, `EMUCLK2` only. `FEATURE_PIPELINE` is **false** (`GetPipelineStages`: "Target does not support pipeline interface"); `FEATURE_TRACE` true (columns Cycle, PM Address, Instruction, RD/WR, Data Address, Data) |

The stall cause is therefore read from the pipeline interface of the 21571 (`GetPipelineEvents`: Stall, NOP, Abort, Fetch Delay, Bubble, Multi-Cycle; the Stall event has 23 causes plus "not available"), not from a register.

### 2. Cost per case (cycles of the sequence, simulator)

21489 columns: pass 1 / pass 2. 21571: cold (pass 1) / warm (pass 2). Model = 1 per instruction. `diff` = rows pinned in `KNOWN_21489` / `KNOWN_21571`.

| Case (category) | 21489 | 21571 cold/warm | Model |
|---|---|---|---|
| nop x1 / x4, comp + 3 nops, lcntr loop of 3, DM read x2 | 1, 4, 5, 13, 2 | same as 21489 (21571: 1, 4, 5, 13, 2) | agrees |
| jump + nop (Conditional/BTB) | 5 | 8 / 4 | 2 |
| delayed jump, 2 nops | 5 | 8 / 4 | 4 |
| call/rts, call(db)/rts(db) (PC Stack Pop) | 13 | 22 / 21 | 4, 8 |
| taken `IF EQ JUMP` (Conditional Branch) | 8 | 15 / 6 | 4 |
| `IF EQ JUMP (DB)` taken | 8 | 15 / 6 | 6 |
| `JUMP` far label (BTB) | 5 | 8 / 4 | 2 |
| lcntr 4 loop of 1 | 6 | 16 / 16 | 5 |
| jump inside loop (Jump Inside Loop) | 13 | 39 / 39 | 13 |
| jump out of loop + `POP LOOP, PCSTK` (Jump Loop Abort) | 6 | 12 / 17 (unstable) | 3 |
| `POP PCSTK` (PC Stack Pop) | 5 | 8 / 8 | 2 |
| `RTS` right after `CALL` (PC Stack Pop) | 14 | 23 / 21 | 5 |
| `RTI` via `CALL` (RTI) | 13 | 22 / not stored | 4 |
| `PM` data read | 2 / 1 | 1 / 1 | 1 |
| `DM`+`PM` dual read | 3 / 2 | 2 / 2 | 1 |
| `COMP` then `R = ASTAT` (ASTAT) | 3 | 4 | 3 |
| ALU then `R = ASTAT` (ASTAT) | 2 | 3 | 2 |
| `R = MODE1` (SYS REG Read) | 1 | 2 | 1 |
| `R = USTAT1`, USTAT1 write then read (SREG Change) | 1, 3 | 1, 4 | 1, 3 |
| `MODE2` write then nop (Mode) | 4 | 8 / 8 | 3 |
| `I2 = const`, `M2 = 0` then `DM(.., I2)` (DAG Load) | 4, 4 | 2, 2 | 2, 2 |
| `R1 = const; I2 = R1` then DM read (DAG Load) | 5 | 7 | 3 |
| ALU result to DM store / next ALU (Compute Forward) | 2, 2 | 2, 2 | agrees |
| load then multiply, ALU then multiply, multiply then MR read (MUL Input) | 2, 2, 2 | 2, 2, 2 | agrees |
| float multiply then fixed multiply (Float MUL Fixed) | 2 | 3 | 2 |
| conditional store then load (Cond Store Load) | 4, 5 | 5, 5 | 4, 4 |
| IOP read (SYSCTL / CMMR_SYSCTL) | 1 | 4 | 1 |
| IOP read + write | 2 | 9 | 2 |
| `IF FLAG0_IN JUMP` (FLAG) | 3 | 3 | 3 |
| `FLAGS` write then flag jump (FLAG) | 5 | 11 / 11 | 5 |
| L2 read / L2 write (External Memory), 21571 only | n/a | 10 / 5 | 1, 1 |
| shift, bset, fix, DM write then read, DM read then write (Multi-Cycle, Bubble) | 2, 1, 1, 2, 2 | 2, 1, 1, 2, 2 | agrees |
| `R = PCSTK`, `R = LCNTR` (LR) | 1, 1 | 2, 2 | 1 |
| 3 DM writes (SLSI), `F = F + F` (DPFP), 2 DM writes | 3, 1, 2 | 3, 1, 2 | agrees |

The 21489 pass 2 equals pass 1 except the two PM-read rows (the first pass pays 1 cycle for the instruction fetch conflict, the cached second pass does not). The 21571 pass 2 differs from pass 1 only for branches and `RTS`/`RTI` (the branch target buffer, **ASSUMED** from the BTB stall cause: warm jump = 3 cycles over the delay slot cost, cold = 7).

### 3. The 25 categories

Pipeline events seen on the 21571 (1000 single-steps over the whole case list): Stall causes **Mode, Conditional Branch, DAG Load, Compute Forward, IOP Write, IOP Read, ASTAT, FLAG, SYS REG Read, Jump Inside Loop, Cond Store Load, BTB, External Memory**, and the NOP event (334 cycles). Not seen: Abort, Fetch Delay, Bubble, Multi-Cycle events.

| Category | Status | Measured cost (21571, cycles of the sequence) |
|---|---|---|
| ASTAT | pinned | `COMP` then ASTAT read +1 (4 against 3 on the 21489), ALU then ASTAT +1 |
| BTB | pinned | jump 8 cold, 4 warm |
| Bubble | probed, event not raised | DM write then read 2, equal to 21489 |
| Compute Forward | probed, raised on MR read after multiply, no extra cycle in the probe | 2 (agrees) |
| Cond Store Load | pinned | store then load 5 (model 4) |
| Conditional Branch | pinned | taken 15 cold / 6 warm, delayed 15 / 6 |
| DAG Load | pinned | `I2 = R1` + use 7 (model 3); `I2 = const` + use 2 (model 2, the 21489 pays 4) |
| DPFP | unreachable: no double-precision instruction in the assembler; `F = F + F` 1 cycle | |
| External Memory | pinned | L2 read 10, L2 write 5 (model 1) |
| FLAG | pinned | `FLAGS` write then flag jump 11 (model 5) |
| Float MUL Fixed | probed, event not raised | 3 (model 2) |
| IOP Read | pinned | 4 (model 1) |
| IOP Write | pinned | read + write 9 (model 2) |
| Jump Inside Loop | pinned | 39 (model 13), identical cold and warm |
| Jump Loop Abort | cost measured, event not raised | 12 cold / 17 warm, not stable |
| LR | probed, event not raised | `R = PCSTK` / `R = LCNTR` 2 (model 1) |
| MUL Input | probed, event not raised | 2 (agrees) |
| Mode | pinned | `MODE2` write + nop 8 (model 3) |
| Multi-Cycle | probed, event not raised | shift, bset, fix 2, 1, 1 (agrees) |
| PC Stack Pop | cost measured, event not raised | `POP PCSTK` 8, `RTS` after `CALL` 21 to 23 |
| RTI | cost measured, event not raised | 22 (model 4); the second `RTI` leaves the core where results are no longer stored |
| SLSI Call Wait, SLSI Wait | unreachable: the 21571 chip definition is core only, no slave interface is driven by a core program | |
| SREG Change | probed, event not raised | USTAT1 write then read 4 (model 3) |
| SYS REG Read | pinned | `R = MODE1` 2 (model 1) |

"pinned" = the cost has a passing replay in `cycle_measured.rs::model_cycle_counts_differ_from_the_21571_simulator_exactly_where_pinned` (and `..._21489_...`) plus `the_21571_branch_costs_are_cold_and_warm_pinned`. The 21489 simulator is a functional model: it costs branches, loops, PM conflicts, mode and DAG latencies and the PC-stack operations, but not IOP, FLAG, ASTAT, SYS REG, L2 or BTB effects (those 21571 rows read the model's own number).

### 4. 21489 simulator inventory

`TpsdkServer` loads, for the target `('ADSP-214xx Family Simulator', 'ADSP-214xx Simulator', 'ADSP-21489')`, from `System/`: `Sim10x.dll`, `simzpls.dll`, `procsharc.dll`, `emucoresharc11.dll`, `emutarget.dll`, `cftarget.dll`, `ADspCommon.dll`, `Symman.dll`, `edg_decode.dll`, `libelf.dll`, `slad.dll` (module list of the process before and after `Connect`). `procsharc.dll` names `ADSP-21489`; **`simzpls.dll` (2.4 MB) is the 214xx simulator**: its labels name `ADSP-214xx Family Simulator`, SPORT0A..7B with per-channel input files, SPI boot loaders and DMA, the FFT accelerator and `MtmDma` (memory-to-memory DMA), IOP register DMA targets and the pipeline phases (Fetch, PreDecode, Decode, Address, Execute) with these stall rules, which the probes confirm: fetch stalls on a 1, 2 or 4 instruction `DO` and on a `PMDA` (PM data access, "PM data fetch conflict"); stall after a write to MODE1; stall nop when a multi-cycle memory access follows; nop override in the delay slot of a non-delayed branch; short loop buffer for loops of 4 or fewer instructions; loop abort and loopback overrides; "External bus conflict"; instruction cache fetch. The earlier scan hits in `Sim10x.dll` and `cyclesim10x2.dll` are Blackfin-family and SHARC+ (`sharcxi`) labels. No DAI, SRU, PCG or PLL labels appear in `simzpls.dll`, but the register groups include all of them (49 groups: DPI/DAI routing and pins, SPORT control and multichannel, SRC, PCG, UART, TWI, SPI, GP timers, PWM, external port SDRAM, power management `PMCTL`, FFT/FIR/IIR accelerators, cache registers).

### 5. ADSP-21573 functional simulator

Target `('ChipFactory Simulator', 'ADSP-21573 Functional-Sim', 'ADSP-21573')` connects and runs core programs headless (`cc21k -proc ADSP-21573`, label `probe.`, **2 s start-up**, no 140 s C-runtime wait). It loads `sharcxi-iss-core-lib`, `-l1c`, `-shbtb`, `-l2ctl`, `-l3ctl`, `-memory`, `-dbg` and `soc-fs-{cdu,cgu,dde,ddr3,ddrphy,dpm,rcu2_3_2,sec,smc,smpu,spu,timer,tru,twi,wdt}-lib`. Register groups (42): CDU0, CGU0, CGU1, CMMR (`SYSCTL`), DMA8, DMA9, DMA18, DMA19, DMA39, DMA40, DMA43, DMA44 (MDMA and peripheral channels), DMC0, DPM0, RCU0, SEC0, SMC0, SMPU0, 2, 3, 9, SPU0, TIMER0, TRU0, TWI0..2, WDOG0 and the core groups. **No SPORT, SPI, UART, PADS or DAI group.** `FEATURE_PIPELINE` and trace are false (functional model, no stall causes); `EMUCLK` is a core counter.

Reset values read: `RCU0_MSG 0`, `RCU0_CRSTAT 3`, `RCU0_STAT 0x21`, `CGU0_STAT 5`, `CGU0_CTL 0x1000`, `CGU0_DIV 0x04084844`, `SPU0_CTL 0xAD`, `WDOG0_CTL 0xAD0`, `DPM0_STAT 1`, `DMA8_STAT 0x6000`, `SEC0_*` 0.

Probes of [sharc-chip-identity](sharc-chip-identity.md) that this target can run (core program `docs/research/sharc-seq/` style, `cc21k -proc ADSP-21573`; a probe was run for P2, P4 and P8 on 2026-11-30):

| Probe | Runs here? | Result of the run |
|---|---|---|
| P1 L2 | yes (also on the 21571) | MDMA test below read and wrote L2 at `0x20004000` and `0x20008000` |
| P2 SEC | **yes** | `SEC0_GCTL = 1`, `CCTL1 = 1`, `SCTL69 = 0x01000005` (CTG 1, SEN, IEN), `RAISE = 69`: `CSTAT1 = 0x200` (ACTV), `CPND1 = 0x45` (SID 69, prio 0), `CSID1 = 0x45` on **both** reads (a read does not clear it), `SSTAT69 = 0x200` (ACT), `IRPTL = 0x8000`; after `SEC0_END = 69`: `CSTAT1 = 0` but `CSID1` still reads `0x45`. Functional model, not silicon: the model's `CSID` is "latched". |
| P3 END | yes | as above |
| P4 MDMA descriptor/register mode | **yes** | register-mode copy DMA8 (source) to DMA9 (dest), 8 bytes, `XMOD 4`, `CFG 0x221`/`0x223`: destination words `0xA5A5A5A5`, `0x5A5A5A5A` arrived within 16 nops; `DMA8_STAT`/`DMA9_STAT` read `0x6000` (idle, no IRQDONE with `CFG.INT = 0`) |
| P5 2D | yes (not run) | needs the same program with `TWOD` |
| P6 peek-port / TRU | yes (not run) | `TRU0_*` group exists; `TWAIT` not run |
| P7 SPI2 | **no** | no SPI module in any 2157x chip definition |
| P8 reset values | **yes** | values above (the 21571 returned "Unimplemented MMR") |
| Timer | partly | `TIMER0_RUN` reads back 1; `TMR0_CNT` read 1 after 12 nops, so the counter does not run per core cycle |
| SPORT, DAI audio DMA, UART | no | no model |

## Implications

* The model lacks, on the SHARC+ (the FX, PNO and ORG cores), not only branch, loop and PM costs but also IOP and L2 access costs, mode and DAG-load latencies, flag/ASTAT/system-register reads and the first-run branch penalty. Order of magnitude per cost (21571, simulator minus model, cycles): non-delayed jump +6 cold / +2 warm, call + return +17 / +16, taken conditional branch +11 / +2, 1-instruction loop +11, jump inside a loop +26, L2 read +9, IOP read +3, IOP read + write +7, `MODE2` write +5, `I2 = Rn` + use +4, `RTI` +18, `FLAGS` write + jump +6.
* The 21489 simulator is a functional model: it has branch, loop, PM, mode, DAG and PC-stack costs only. Because FX, PNO and ORG are SHARC+, cycle parity for them can only follow the 21571 column; SY1SY2 and SMP (21489 family) follow the 21489 column.
* The stall counters cannot be read; the pipeline interface (21571 only) gives per-cycle stall causes in single-step mode, with the limits above.
* Recommendation for bean `ns4-f8ya`: do not add a flat table first. Branch-like effects (jump, call/return, conditional branch, loop, `RTI`, `POP PCSTK`) depend on cold or warm BTB state and explain most of the total (`CALL`+`RTS` = 22 cold, 21 warm, so the BTB barely helps returns), so a cold cost by instruction class is the first step; then IOP and L2 accesses (4 to 10 cycles each), `MODE`/`FLAGS` writes (+4 to +6), and DAG load latency. Audio output does not depend on it; only ISR spacing and `TPERIOD`-type stopwatches do. Whether the JIT and AOT should carry the table is a speed measurement the bean still owes.

## Follow-ups

1. Cross-check a cycle budget: ISR spacing in the FX start-up against the 21571 table.
2. Rerun the probes on the 21571 with the 'warm' run of every case in a loop (the second `RTI` and `Jump Loop Abort` rows are unstable), and with real BTB-aliasing layouts.
3. Run P5, P6 and a timer probe (`TIMER0_TMR0` PWM, counting) on the 21573.
4. Update `cces-simulator-inventory.md` (PR #764) with sections 4 and 5 above after it merges.
5. Binary disassembly was not needed: every cost was explained by the probes and the string labels.
