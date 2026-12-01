# SHARC core probe: ASTAT.AF and core timer latency (ADSP-21489 simulator)

Checked: 2026-11-29.
Sources: CCES 2.12.1 ADSP-21489 simulator (full licence), `docs/research/sharc-seq/gen_core_probe.py`, `core_fixture.txt`, `core_measured.txt`, `core_names.json`; PRM Figure 5-2.
Question: do the two ASSUMED core facts of the model (a fixed-point ALU op clears `ASTAT.AF`; core timer start latency 2 and stop latency 1) hold on the simulator?

## Method

`gen_core_probe.py` writes `core.asm` (125 output words). Part A presets `ASTAT = 0x400` (AF), runs one instruction and stores ASTAT, for 19 instructions. Part B sets `TPERIOD = TCOUNT = 1000`, sets `MODE2.TIMEN`, runs K = 0..6 NOPs, stores `TCOUNT`, clears `TIMEN`, runs J = 0..4 NOPs, stores `TCOUNT`, then 4 more NOPs and stores it again. Built and run as in `sharc-loops.md`; `core_measured.rs` (`crates/nord-sharc/src/core/core_measured.rs`) runs the same machine code on a `Core` and compares all 125 words.

## Findings

| Fact | Simulator | Old model | Now |
|---|---|---|---|
| Fixed ALU op (14 forms) with AF preset | AF cleared | cleared (ASSUMED) | VERIFIED |
| Multiply, shift, NOP with AF preset | AF kept | kept | VERIFIED |
| `TCOUNT` read after `BIT SET MODE2 TIMEN` and K NOPs | `1000 - K` | `1000 - max(K - 1, 0)` | `START_LATENCY = 1`, VERIFIED |
| `TCOUNT` after `BIT CLR MODE2 TIMEN` | 4 below the value read just before, for every J (the count has stopped by the first read) | 2 below | `STOP_LATENCY = 2`, VERIFIED |

The `TCOUNT` read after the stop is the same for J = 0..4 and equals the read 4 NOPs later: the count really stops. The old PRM-figure latencies (2 and 1) were off by one decrement at the start and two at the stop.

## Implications

* `timer.rs` constants changed (`START_LATENCY` 2 to 1, `STOP_LATENCY` 1 to 2); the interpreter, JIT and AOT read them from this one place. The unit tests that pinned the old numbers (`timer.rs`, `diff_chain.rs`) moved by one or two cycles. The firmware's own timer use (FX stopwatch, `TPERIOD = 0xFFFFFFFF`) shifts by one cycle of 2^32.
* The `AF` clear in `alu.rs` and the uop ALU handler is VERIFIED; no behaviour change.

## Follow-ups

* Interrupt entry latency (`ENTRY_STALL = 4`, ASSUMED from PRM 4-30) is not measured: it needs a software-raised interrupt on the simulator.
* `MODE1.SRCU` swap, PC stack overflow, `FADDR`/`DADDR` and the SIMD STKY pairing were probed later: [sharc-core-facts-probes](sharc-core-facts-probes.md).
