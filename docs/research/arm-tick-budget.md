# Research: what one 24 kHz ARM tick is, how many instructions the firmware needs in it, and what the engine's 200,000 changes (audit row A01)

- **Checked:** 2026-11-28 (`origin/main` `3abea84`)
- **Sources (local, never committed, D20 and D128):** the OS v1.68 update `Update Nord Stage 4 OS v1.68.exe` from the vendor's download page, container cut out with the header scan of `os_update::find_container` (4,038,888 bytes, `fnv1a64 61eb4b85d225b702`, `ns4 firmware info`), unpacked with `ns4 inspect --verify --unpack`: `bank0_CODE.bin` (5,500,432 bytes, `fnv1a64 d920a0f658818463`), `bank0_SRAM.bin` (64,640 bytes, `0b31367d63239d56`), `bank1_CODE.bin` (798,912 bytes). The five DSP images from `tools/ns4_dsp_images.py`, flat images from `tools/ns4_dsp_ldr.py` (FX, PNO, ORG) and `tools/ns4_dsp_raw.py` (SY1SY2, SMP). Code: `crates/nord-lle/src/tick_budget.rs`, `crates/nord-tools` `arm-tick-census` and `lle_engine_run`, `crates/nord-arm` `machine/regtrace.rs`. Data (counts, addresses and digests only): [arm-tick-census-v168-formatted.txt](data/arm-tick-census-v168-formatted.txt), [arm-tick-census-v168-blank.txt](data/arm-tick-census-v168-blank.txt), [arm-tick-clock-scan-v168.txt](data/arm-tick-clock-scan-v168.txt), [lle-engine-run-tick-budget-v168.txt](data/lle-engine-run-tick-budget-v168.txt). Background: [arm-tick-timers](arm-tick-timers.md) (D130), [arm0-rust-runtime](arm0-rust-runtime.md), [lle-assumptions-audit](lle-assumptions-audit.md) row A01, [dsp-frame-rate](dsp-frame-rate.md), [audio-clock](audio-clock.md) (D266), [lle-engine-run](lle-engine-run.md).
- **Question:** What is one real 24 kHz tick (core clock, tick source, instructions that fit), how many guest instructions does the firmware really execute per tick in boot, program load, key events and idle, and does the engine's `TICK_INSNS = 200,000` per tick only cap that work or change when the ARM's messages reach the DSP passes?

Tags follow `.agents/rules/provenance-in-code.md`. Every count below is a counter of the deterministic interpreter; no clock was read (a second run of each tool prints a byte-identical report).

## 1. Short answer

| Question | Result | Tag |
|---|---|---|
| Tick source | Timer0 TIM34, `PRD34 = 0x3E8` (1,000) on a 24 MHz input: **24,000 Hz, 41.667 us**, interrupt 22. The store is seen at `0xC00502E0` (twice) in a boot; `PRD12 = 0xFA` (96 kHz, no interrupt) at `0xC0069564`; `TCR` continuous | VERIFIED (run, `arm-tick-census run`); the 24 MHz crystal behind it ASSUMED |
| ARM core clock | **Not seen in the update.** No store to the PLL0 window `0x01C11000..0x01C12000` in a whole boot (0 stores); the only PLL0 literals are a reset-reason read (`RSTYPE`, `0xC0067160`) and the software-reset routine (`RSCTRL` key `0x5A69`, `0xC006D1A0` in bank 0, `0xC0020744` in bank 1). The boot loader most likely programs PLL0 | EMPIRICAL (one boot of bank 0, 0 stores) plus a literal-pool scan of both banks that a computed base would escape; not VERIFIED |
| What the firmware believes | The integers `456,000,000` (data word `0xC027AA30`, next to `F / 2`, `F`, `2 F`; bank 1 `0xC00900B8`) and `228,000,000` (exactly half; the module clock the SPI divider routine divides by: `0xC0011574`, `0xC0011590`, `0xC001180C`, bank 1 `0xC0003F10`). An aligned word scan of both banks finds no `300,000,000` or `375,000,000` (a constant built from parts would escape it). The 24 MHz word is in three pool cells (`0xC0050370`, `0xC00698F4`, `0xC029EE84`) | EMPIRICAL as firmware constants (aligned word scan); the board value ASSUMED |
| Cycles per tick | `456 MHz / 24 kHz` = **19,000** (12,500 at the 300 MHz the repository assumed before, 15,625 at 375 MHz) | ASSUMED (the clock; the division is exact) |
| Instructions per tick | `19,000 / CPI`. ARM926EJ-S is single issue and in order, so CPI >= 1 and **19,000 is a ceiling**. Typical control code is above CPI 1 (cache misses, load-use, branches, 16 bit device accesses); no source in the repository fixes it | ceiling ASSUMED (clock), CPI ASSUMED |
| The engine's figure | 200,000 per tick = 4.8 G instructions/s at 24 kHz: **10.5 x the ceiling** (CPI 1), 24 x the 8.3 k of the legacy per-ms figure `200,000 / 24` | ASSUMED (the ceiling's clock; the ratios are exact) |
| What the firmware needs per tick (idle, keys) | median **4,640 to 4,700** (24 to 25 % of the ceiling), p99 7.3 k to 8.0 k; the timer interrupt handler is 333 to 347 instructions (median) | EMPIRICAL (counters) |
| Heaviest tick | 8 held keys: one tick of **15.4 k to 19.5 k** (the UART handler alone 12.5 k to 15.1 k); the load phase has handlers of up to 98 k instructions in one tick | EMPIRICAL |
| Program load | one non-idle stretch of about **6.5 M instructions** (33 ticks at 200,000; 384 ticks at 19,000; 886 at 8,333) | EMPIRICAL |
| Is 200,000 a cap or the amount executed? | **A cap in idle and on key events** (they need 4.7 k, idle skipping fast-forwards the rest, nothing changes). **The amount executed in the load stretch**: every tick of the stretch runs the whole budget, so the 6.5 M instructions pass in 1.4 ms of engine time instead of 16 to 36 ms | EMPIRICAL |
| Effect on the DSP side | The first half of the messages arrives at nearly the same pass (median delivery pass 132 against 150 at 19,000), the last decile 2.4 x later at the ceiling (pass 211 against 507) and 4.5 x later at 8,333 (940). The message **set** differs by 3 of 14.4 k messages (periodic Leslie updates). The delivery pass digest and 5 of 7 core digests differ between the legacy budget and every other one; host audio and the SY and FX 1 cores are equal | EMPIRICAL |

## 2. The tick, from the firmware

`arm-tick-census run CODE SRAM --eeprom formatted` boots the image with a store census on the clock-related register windows (`regtrace.rs`; the pages carry the store hook the device models already use, the guest sees the same memory) and prints what the boot stored.

| Window | Stores in the boot | What they say |
|---|---|---|
| PLL0 `0x01C11000` | **0** | the update was not seen programming the core PLL |
| PLL1 `0x01E1A000`, UART0, UART1 | 0 | not used |
| Timer0 `0x01C20000` | 24 | `TGCR` 4 then 7 (unchained 32 bit halves), `PRD12 = 0xFA`, `PRD34 = 0x3E8`, `TCR = 0x00800080`: the 24 kHz tick |
| I2C0 | 245,846 (301 distinct; 1,466,406 with a blank EEPROM) | `ICPSC = 2`, `ICCLKL = ICCLKH = 5`: with a 24 MHz module input the bus runs at 24 / 3 / 22 = 364 kHz, a fast mode figure. The same ratios on a 114 MHz `SYSCLK4` would give 1.7 MHz, so the I2C block says nothing about the core clock; it fits the 24 MHz input |
| SPI0, SPI1 | 29 and 1,792 | stores to the SPI format and data registers; the format routine builds the prescale by dividing the constant 228,000,000 by the requested rate |
| UART2 | 10 | `IER`, `LCR = 3`; **no divisor write** (`DLL` or `DLH`) in a boot, so the MIDI baud divisor is not stored on this path and gives no clock either |
| SYSCFG0 `0x01C14000` | 33 | unlock keys and `CFGCHIP2` (`+0x184`) ending in `0x4B42`: low nibble 2 is, by the AM1808 field table recalled from memory and not re-read (ASSUMED), `USB0REFFREQ` = 24 MHz, a second place where the firmware writes that reference |

Static check (`arm-tick-census scan`, [clock scan](data/arm-tick-clock-scan-v168.txt)): the PLL0 base literal occurs twice in bank 0 and once in bank 1; all three users were read: the `RSTYPE` read and two software-reset routines (reset-reason words into `0x8001FFF4`, the key `0x5A69` into `RSCTRL`, then `SWRST` cleared and a spin). Bank 1 is a second image with the same board support code and the same two clock integers.

**What this settles and what it does not.** The tick is 24 kHz by firmware (VERIFIED). The firmware states 456 MHz and 228 MHz, never 300 or 375, which is the best evidence the update holds; the repository's earlier "300 MHz" and "375 / 456 MHz" came from notes, not from the image. The boot loader (outside the update) decides the real PLL0. The AM1705 data sheet grade, the SPI1 clock on a scope or the loader's PLL0 writes would settle it (OQ46).

**CPI.** ARM926EJ-S is a single-issue in-order five-stage core (ARM TRM, recalled, ASSUMED), so one instruction per cycle is the ceiling. Where it really sits depends on the caches (the harness stubs the MMU enable, so the firmware's cache set-up is not exercised) and on device access times; the repository's "IPC 0.5 to 0.8" ([arm0-rust-runtime](arm0-rust-runtime.md)) is itself ASSUMED. A cycle model of the busy stretches was **not built**: its inputs (cache size and state, wait states of the external memory and of the peripheral bus) are all unknown, so it would give a number with the same ASSUMED label as the ceiling. The ladder below is the sensitivity instead.

| Clock | CPI 1.0 | CPI 1.25 | CPI 1.5 | CPI 2.0 |
|---|---|---|---|---|
| 456 MHz (firmware constant) | 19,000 | 15,200 | 12,666 | 9,500 |
| 375 MHz | 15,625 | 12,500 | 10,416 | 7,812 |
| 300 MHz | 12,500 | 10,000 | 8,333 | 6,250 |

`200,000 / 24 = 8,333` is the legacy per-ms figure scaled to a tick; it equals 300 MHz at CPI 1.5. The engine's own 200,000 per 41.67 us needs 4.8 GHz at CPI 1.

**Pass cadence.** One pass is 2 frames at `F` = 43,402.34375 Hz = 46.0805 us (D266), so 0.9042 passes per tick (`clock.rs`: 21,701 passes per second) and 1.106 ticks per pass. The 2.949 ms of a 128 frame buffer is 64 passes or 70.8 ticks, not one pass. The engine delivers a message before the target node's next pass and has no latency model between the ARM store and the DSP (row A06); with the ceiling budget the ARM's own work spans 1 to 1.7 passes per tick at most.

## 3. What the firmware needs per tick (counters)

`arm-tick-census run` runs the phases of `arm-lle-bench` (load, idle, key 1 on and off, 8 keys on and off) at scale 300 (2,400 load ticks, 900 idle, 600 per key phase) on a clone of the booted machine, once per budget. `need` per tick is the instructions executed (idle probes included) plus the interrupt handlers (the timer handler, and on a key tick the UART handler), with the spin that idle skipping fast-forwards excluded; a tick is **bound** when nothing was skipped, so its `need` is a lower bound.

EEPROM: `--eeprom formatted` is the image a first blank boot leaves behind; it boots in 232,422,542 virtual instructions (blank: 516 M), the shape the earlier notes report (232.8 M for v1.68 with a stored program). The factory restore bank and a Store through the panel keys were not available (the Python harness that makes that EEPROM is v1.66 only), so **no stored program is loaded**: the load stretch is the firmware's start-up program load (15.3 k messages, as in [lle-engine-run](lle-engine-run.md)).

Budget 200,000 (the engine today) and 19,000 (ceiling), instructions per tick; messages by phase-relative tick (first / p10 / p50 / p90 / last):

| Phase | need p50 | p99 | max | bound ticks | messages | message ticks, 200,000 | message ticks, 19,000 |
|---|---|---|---|---|---|---|---|
| load (2,400 ticks) | 4,647 / 4,699 | 200,280 / 20,815 | 202,111 / 101,913 | **33** / **384** | 15,317 / 15,314 | 3 / 51 / 147 / 234 / 2,364 | 4 / 52 / 166 / 561 / 2,272 |
| idle (900) | 4,638 / 4,699 | 7,321 / 7,974 | 10,226 / 10,454 | 0 / 0 | 9 / 12 | periodic | periodic |
| key 1 on (600) | 4,638 / 4,699 | 7,321 / 7,974 | 10,223 / 8,749 | 0 / 0 | 9 / 6 | periodic | periodic |
| key 8 on (600) | 4,638 / 4,699 | 7,574 / 7,974 | 16,878 / 16,900 | 0 / 0 | 6 / 9 | periodic | periodic |
| key 8 off (600) | 4,638 / 4,699 | 7,321 / 7,974 | 15,660 / 15,358 | 0 / 0 | 9 / 6 | periodic | periodic |

(`a / b` = budget 200,000 / budget 19,000.) The full tables for 15,625, 12,500 and 8,333 are in the data file; the load stretch is 33 x 200,000 = 6.6 M, 384 x 19,000 = 7.3 M, 466 x 15,625 = 7.3 M, 588 x 12,500 = 7.4 M and 886 x 8,333 = 7.4 M instructions (the budgeted ticks include a little idle work).

- **Idle and keys fit.** 4.7 k per tick against a 19 k ceiling; even at 8,333 the median tick is 56 % of the budget, and only 3 to 5 of 600 key ticks and 5 of 900 idle ticks are bound (the periodic list entries). Key events produce **no DSP message** here beyond the periodic ones (6 to 12 per phase in every phase, key or not): the keybed and key word path is A02, not this row.
- **The load stretch is the only place the budget decides timing.** It is non-idle work cut into ticks: 33 ticks (1.4 ms of engine time) at 200,000, 384 (16 ms) at the ceiling, 886 (37 ms of ticks) at 8,333.
- **The timer handler is small (about 340 instructions) but not always.** In the load phase single ticks have handlers of 97 k to 98 k instructions (the context 3 ring drain), 5 ticks of the ceiling. On hardware a handler of that length would swallow timer interrupts; the engine counts exactly one tick per handler call. Open (OQ47).
- **The budget is not an exact twin of the hardware's.** The engine runs the handler after the budget, so a tick costs `budget + handler`; the hardware's tick includes it. At the ceiling that is 333 of 19,000 (1.8 %).

## 4. What the budget changes in the engine

`lle_engine_run --tick-budget B --delivery`, v1.68 images, formatted EEPROM, 4,000 ticks (3,616 passes), `NoteOn` at tick 1,500 and `NoteOff` at 3,000, one run per budget (two runs at the ceiling give the identical digest). Counters only: [data](data/lle-engine-run-tick-budget-v168.txt). The engine is still silent ([lle-engine-run](lle-engine-run.md)), so the host buffer is all zero at every budget and the pass outputs to compare are the cores' state (registers, step count, data window `DM 0x90000..0x100000`) and the pass at which each message is delivered.

| `--tick-budget` | ARM messages | delivered | delivery pass first / p10 / p50 / p90 / last | content digest | pass-and-order digest | full digest |
|---|---|---|---|---|---|---|
| legacy (200,000) | 15,335 | 14,423 | 2 / 45 / 132 / 211 / 3,504 | `17337c72dfbacc49` | `6b0ceed4f36a38ce` | `8996d3306232e0a3` |
| hardware (19,000) | 15,332 | 14,420 | 3 / 47 / 150 / 507 / 3,421 | `5663d2e86a14954f` | `fc441e3d600a1ffe` | `4a916217ccb9be6e` |
| 15,625 | 15,332 | 14,420 | 4 / 47 / 155 / 578 / 3,494 | `5663d2e86a14954f` | `16ebf20958a33a04` | `0230f96ea9b61b48` |
| 12,500 | 15,332 | 14,420 | 5 / 49 / 162 / 679 / 3,595 | `5663d2e86a14954f` | `2ce88e6f1da4fc07` | `8851da3fde6e710c` |
| 8,333 | 15,326 | 14,414 | 8 / 55 / 187 / 940 / 3,408 | `916db7d119d6e36b` | `9306525244ea2027` | `490a53a6be1220ff` |

- **Host audio: identical** (`60872a6bae954d25`, silent) at every budget, so the budget does not change a pass output the engine produces today; this says nothing about a budget once the engine makes sound.
- **Core state: different.** `sy` and `fx1` digests are equal at all five budgets (SY gets no message; FX 1 receives words whose pass does not matter in this window); `pno1`, `pno2`, `org2`, `smp` and `fx2` each differ between the legacy budget and every other one (and `pno1`, `pno2`, `org2`, `fx2` between any two budgets; `smp` is equal at 19,000 and 15,625), because the same words land in other passes.
- **The message set changes by 3 messages** between 200,000 and any ceiling-class budget (the Leslie rotor words depend on the tick they run in) and is equal at 19,000, 15,625 and 12,500. The pass delivery changes shape: median 132 to 150 (+14 %), p90 211 to 507 (2.4 x).
- Both digests of the same budget are equal over two runs, so the difference is the budget, not noise.

**Verdict.** The 200,000 is harmless for idle and keys and **does change message timing** in the load burst (the last decile of the messages arrives 2.4 x to 4.5 x later on the hardware-like budgets) and with it every core digest of the tone chips. The first half of the program load is timer gated, so it hardly moves. Whether the later words matter for sound is not known: no key word reaches a DSP yet (A02).

## 5. Decision and what stays

D268 (proposed) adds `TickBudget` (`legacy` 200,000, `hardware` 19,000, any count) behind `lle_engine_run --tick-budget` and `Arm0::set_tick_budget`, derives the hardware figure from the two clocks in one tested module, and **keeps `legacy` the default**: switching it changes every golden digest in the repository (`lle-engine-run.md` `a27fa5bec6dce499`, the `lle-gates` baselines) and the owner has not accepted a CPI. The switch is one line, `DEFAULT_TICK_BUDGET` in `crates/nord-lle/src/arm.rs`, pinned by a test.

**Required changes in `lle-gates` (merged in PR 706; its files are not edited here):**

1. Its ARM groups default to `--budgets 200000,300000,456000` (`lle_gates/args.rs:71`). `args.rs:38,68` calls them per 1 ms tick, but the group names (`groups.rs:165`, "insns per tick") and `lle-gates-howto.md` (lines 52 and 70) call them instructions per tick. They are correct as instructions per **1 ms** (`arm-lle-bench`'s framing: 200 M, 300 M, 456 M instructions per second); per 24 kHz tick they are 8,333, 12,500 and 19,000, the ladder of section 2. Say "per 1 ms" in the group names, the report and the howto, and print the per tick equivalent.
2. The gate "every tick under 1 ms" measures a tick that the hardware splits into 24 interrupts. For the engine's tick the budget is 41.67 us of ARM time. Add an engine-framing group that runs `Arm0` ticks of `TickBudget::Hardware` (19,000) and gates the host time per tick against 41.67 us (or per 24 ticks against 1 ms).
3. The exit code is expected to be 1 with the default budgets because tier 2 fails the 300,000 and 456,000 per ms rows; those rows are the ceiling (456,000 per ms is exactly 19,000 per tick), so the gate should say "the ceiling fails", not "an optional budget fails".
4. Reuse `arm-tick-census` counters (bound ticks, `need` percentiles) instead of timings where a gate only needs to know whether the firmware fits.

## 6. Tags changed or kept

| Item | Before | After |
|---|---|---|
| `nord-lle` `TICK_INSNS` (`arm.rs`) | ASSUMED, harness convention | ASSUMED while it is the default; the derived value and its evidence are in `tick_budget.rs` |
| `TIMER_HZ` 24,000 (`tick_budget.rs`) | VERIFIED (D130) | ASSUMED (the 24 MHz input); `PRD34 = 1,000` VERIFIED, store listed by `arm-tick-census run` |
| `CPU_HZ` 456,000,000 | assumed 300 or 375 or 456 MHz | firmware constant, ASSUMED for the board; no PLL0 store in one boot (EMPIRICAL) |
| `HARDWARE_TICK_INSNS` 19,000 | none | ASSUMED: a ceiling only if the clock is 456 MHz, at CPI 1 (the division is exact) |
| `boot.rs` `CHUNK` | ASSUMED, "1 ms tick" | ASSUMED, boot-loop chunk only; boot messages land before pass 0, no engine timing depends on it |
| `tools/arm_steady.py` `INSNS_PER_TICK` | ASSUMED, "1 ms" | ASSUMED, a per-ms figure applied per 24 kHz tick by the harness; left unchanged (it fixes every capture) |
| `docs/specs/arm0-runtime.md` time model | "1 tick = 1 ms = 200,000" | per-ms figure and per-tick figure stated apart |

## Implications

- The audit's headline A01 is half right: 200,000 per 41.67 us is 10.5 x the ceiling, but only the program load notices; idle and key handling need 4.7 k.
- Any claim about ARM to DSP message timing in the load burst is a function of the budget (2.4 x to 4.5 x for the last decile); until the CPI is known, quote it as a range, not a number.
- The ARM fits the real-time budget with room at the ceiling in idle and on keys; the 6.5 M stretch needs 384 ticks (16 ms) at the ceiling, about 33 ms at CPI 2.3 (6.5 M x 2.3 / 456 MHz), the 8,333 run spans 37 ms of ticks.
- The engine's tick model has a second term the hardware lacks: a handler of up to 98 k instructions in one tick (OQ47).

## Follow-ups

1. OQ46: the board's PLL0 (boot loader dump, SPI1 clock on a scope, or the AM1705 grade) and the CPI of the load stretch.
2. OQ47: what the 98 k instruction handlers are and what the hardware does with the timer interrupts that fall inside them.
3. A stored program in the EEPROM (the load stretch of a real program, not the start-up one) once the Store can be driven on v1.68.
4. Accept D268 and flip `DEFAULT_TICK_BUDGET`, rebaseline `lle-engine-run.md`, the gate baselines and `lle-gates`.
5. The consumer of the `456,000,000` word (`0xC027AA30`) was not traced.

## Reproduce

```bash
cargo build --release -p nord-core --bin ns4 -p nord-tools --bin arm-tick-census --bin lle_engine_run
# update file: container cut out as in os-update-input.md, then
ns4 inspect container.bin --verify --unpack target/fw168
arm-tick-census scan target/fw168/bank0_CODE.bin
arm-tick-census run target/fw168/bank0_CODE.bin target/fw168/bank0_SRAM.bin --eeprom formatted \
  --save-eeprom target/lle168/arm/eeprom.bin
# DSP images as in lle-engine-run.md (tools/ns4_dsp_images.py, ns4_dsp_ldr.py, ns4_dsp_raw.py), then
for b in legacy hardware 15625 12500 8333; do
  lle_engine_run --dir target/lle168 --ticks 4000 --runs 1 --note-on 1500:60:100 --note-off 3000:60 --tick-budget $b --delivery
done
```
