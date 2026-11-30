# SHARC interrupt entry latency on the simulator

Checked: 2026-11-29.
Sources: CCES 2.12.1 ADSP-21489 simulator (trial licence, headless `sim_run.py`), probe `docs/research/sharc-seq/gen_irq_entry_probe.py`; PRM rev 2.4 4-30.
Question: how many cycles pass between an interrupt being latched and the first instruction of its vector (`ENTRY_STALL` in `crates/nord-sharc/src/core/interrupts.rs`, ASSUMED 4 from PRM 4-30), and how many instructions still complete in between?

## Method

* The probe copies four ISA words (`r1 = tcount; r2 = r5; rti; nop`, section `seg_int_code`) into vectors 4 (`TMZHI`) and 38 (`SFT0I`) of the internal table with 48-bit PM moves. **The table is at normal-word `0x8C000`** (the LDF section `mem_iv_code`); the earlier attempts wrote `0x80098`, which is not the table, so the run died. `leaf` code runs from `0x124300` in short-word space.
* The core timer runs (`MODE2.TIMEN`, `TPERIOD = 0x7FFFFFFF`); R5 counts executed instructions (`r5 = r5 + 1`, one cycle each). The vector reads TCOUNT (R1) and R5 (R2). Each case stores R3 (TCOUNT just before the interrupt), R1, R2, R5 and R6 (TCOUNT at the end).
* Case A, K = 0..7: `bit set irptl 0x10000000` (SFT0I), then K adds. Case B, P = 10..17: TCOUNT = P, `TIMEN` set, R3 read, 40 adds; `TMZHI` is unmasked, so it fires when TCOUNT reaches 0. Case R, an extra check: 5 consecutive TCOUNT reads around an expiry (TPERIOD 6): `... 2, 1, 0, 6, 5 ...`, so the zero is read for one cycle and the reload is the next cycle (period `TPERIOD + 1`, as modelled).
* `dxe2fixture.py --nw` cuts the 48-bit vector table into the fixture (`nw ADDR hex` lines, least significant byte first) and `--nwcopy` writes the words the probe's copy loop leaves behind; the fixture starts after the loop (`_probe_go`), because the model has no 48-bit PM data access to its code store. `irq_entry_measured.rs` runs the rest of the machine code on a `Core` and compares all 81 words.

## Findings (all VERIFIED: the model matches every word after the change)

| Source | Instructions that complete after the latch | Idle cycles before the vector |
|---|---|---|
| `bit set irptl` (software) | 2 (R2 = `min(K, 2)`; TCOUNT of the vector 8 below R3 for every K) | **4** (8 - the write - 2 executed - 1) |
| timer expiry (`TMZHI`) | 1 (R2 = P: the add of the cycle where TCOUNT reads 0 completes, the next does not) | **5** (the vector reads TCOUNT = `TPERIOD - 5`, six cycles after the zero) |

* **`ENTRY_STALL = 4` is right for a software latch** and equals the PRM figure. The timer path takes one more idle cycle and one instruction less to run on; the total from the zero count to the vector is 6 cycles, from the write to the vector 6 cycles.
* `RTI` from the vector: the next instruction runs **3 cycles late** after `SFT0I` and **4** after `TMZHI` (the status stack pop). The model had no return penalty; `RETURN_STALL = 3` and `STATUS_POP_STALL = 1` are new. Only `TMZHI` was measured among the five status-stack interrupts.
* Not measured: peripheral and stack-event interrupts (they keep the software figures, ASSUMED), a delayed `RTI (DB)`, nesting, `LIRPTL` writes (same path as `IRPTL`, ASSUMED).
* `IDLE` (kind I of the generator, not pinned): the vector starts 6 cycles after the zero, as running code does, but in some runs the core runs one instruction after the wake-up first (7 cycles, R5 one higher and that instruction executed twice). Which of the two happens did not follow the period, the previous case or a leading `nop` or two in the runs tried, so the model keeps `ENTRY_STALL + 1` from `IDLE` and the fixture has no `IDLE` case.

## Model changes

`interrupts.rs`: `SOFT_RUN_ON = 2`, `ENTRY_STALL = 4` (now VERIFIED), `TIMER_RUN_ON = 1`, `TIMER_ENTRY_STALL = 5`, `RETURN_STALL = 3`, `STATUS_POP_STALL = 1`; `IrqState::{hold_until, entry_stall}` carry the run-on and the stall of the latest latch (compared by the uop verifier). `timer.rs` carries the start/stop latencies of PR #752 (identical hunk, the probe's absolute TCOUNT values need them). Pinned tests that moved: `irptl_is_software_writable_except_emui_and_rsti` (three steps before the vector) and `poke_forces_checked_loop` (two more steps), both now follow the measured run-on.

## Implications and follow-ups

* Interrupt-heavy timing of the model (ISR start, ISR length) shifts by 1 to 2 cycles per entry and 3 to 4 per return; audio-rate loops are not affected in output, only in `EMUCLK` and timer reads.
* Open: peripheral (SPORT, DMA) interrupt entry, `IDLE` wake-up, nested entry, delayed `RTI`, a SIMD or loop-end boundary at the latch; each needs its own probe (`gen_irq_entry_probe.py` takes a case list: `A3 B12 I10 R4`).
