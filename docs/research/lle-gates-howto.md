# lle-gates: measuring the LLE gates

- **Checked:** 2026-11-28
- **Sources:** `crates/nord-tools/src/bin/lle_gates.rs` and `lle_gates/`, reusing `runner::uop_report::measure`, `lle_sharc_bench/job.rs` (booting and arming), `arm_bench::run_all` (the `arm-lle-bench` phases), `tools/uop_gates.py`; gate rows from [sharc-compiler-design.md](sharc-compiler-design.md) section 12 and [arm0-jit-design.md](arm0-jit-design.md) section 13; commands from [sharc-lle-realtime.md](sharc-lle-realtime.md) ("Reproduce") and [sharc-kernel-speed.md](sharc-kernel-speed.md).
- **Question:** how do we take the G2/G3 numbers of the SHARC uop engines and the ARM0 tick loop in one run, on one host, without fooling ourselves?

`lle-gates` supersedes the skeleton `arm_sb_ab.rs` (its protocol, bands and 25 % rule are the origin of this tool's; it measures nothing) and is the wall-clock driver the design rows G3, G3-RT and ARM G2 point at. Counts (G2 structure, K3) stay in `tools/uop_gates.py`, which the tool runs for you.

## Run it on the owner's machine

Real timings belong on the owner's machine, not in a cloud container (shared, throttled, noisy CPU). The tool refuses when the host is busy, but a quiet cloud VM is still not the target hardware.

```bash
cargo run --release -p nord-tools --bin lle-gates -- \
  --org-msgs target/lle/org2.msgtokens --uop-ranges probe \
  --json lle_gates.json --uop-reports uop_reports.json
```

- The target is `lle-gates` (a hyphen). Cargo features go before the `--`: `cargo run --release -p nord-tools --features nord-sharc/uop-native --bin lle-gates -- ...` adds the native row; without it that row says why it is missing.
- No firmware, wiring check only: `--synthetic` (no gate verdicts, the poll core is 11 steps).
- Close other programs first. Pin the process and raise its priority yourself, the tool does not: on Windows `start /affinity 0x1 /high` (pick one core of one CCD on a two-CCD Ryzen, so a migration cannot show up in the bands), on Linux `taskset -c 2 nice -n -5`. Per-pass timing (wall clock plus thread cycle counter) costs about 1 to 2 % of a 46 us pass, the same for every engine.

## Files it reads

Nothing is committed (D128); everything is the user's own, under git-ignored `target/`.

| What | Looked for, in order | Option |
|---|---|---|
| ORG Core2 raw SRAM image | `--org-image`; else under `--sram-dir`, `target/sram`, `target/fw168/sram66`: `ORG/core2_sram.bin`, `2_ORG/core2_sram.bin` | `--org-image`, `--sram-dir` |
| PNO Core2 raw SRAM image | the same with `PNO`, `1_PNO` | `--pno-image`, `--sram-dir` |
| PNO Core2 preset | `org` (PNO Core2 shares the `0x125C88` loader entry; `pno` is PNO core 1) | `--pno-preset` |
| ORG / PNO message script | none: the pass is then an idle-state pass | `--org-msgs`, `--pno-msgs` |
| ARM0 OS code, SRAM, EEPROM | `<fw>/bank<N>_CODE.bin`, `<fw>/bank<N>_SRAM.bin`, `<fw>/eeprom_image_256k.bin`, `--fw` default `target/fw_unpacked` | `--fw`, `--bank`, `--eeprom` |

`--fw` covers the ARM files only; the SHARC images come from the SRAM directories. A missing file skips that part with a message listing where it looked and exits 0; an unreadable or empty file, or an ARM image that does not boot, is a failure (exit 3).

**Workload.** The ORG G3 threshold (115 us = 161 us / 1.4) is for the pass measured with the load messages `target/lle/org2.msgtokens` (912 messages). Without `--org-msgs` the pass is an idle-state one and G3 and G3-RT can PASS where the design's workload would not. Every row prints its steps per pass, the mean over the measured passes: the design brief gives 6,280 steps per ORG Core2 pass, which `sharc-compiler-design.md` tags ASSUMED (it records 5,953 for an 8-voice pass), and a review of #706 reports that figure as the one of pass 0, the pass that takes the load messages. The measured passes start after `--warmup` passes, so check the steps per pass on a measured pass of YOUR run (compare `--warmup 0 --passes 1` with the default) and do not assume 6,280 before believing a G3 verdict.

**AOT row.** It needs the whole-pass module compiled into the binary: generate the modules as in the "Reproduce" section of [sharc-lle-realtime.md](sharc-lle-realtime.md), then build with `NORD_SHARC_AOT_HOT="ORG2=...;PNO2=..."` and pass `--aot-tag-org ORG2 --aot-tag-pno PNO2`. Without a tag the row says `n/a: needs an AOT tag` and the G3 speedup gate is `n/a`.

**G2 counters.** `--uop-ranges probe` is the useful mode: it translates only the code the passes run. The default `extent` takes data tables for code, so stores into them count as `smc` and G2 `smc == 0` fails for that reason.

## What CI covers

CI and `cargo test` run the tool only on the synthetic poll core (11 steps per pass, no gate verdicts) and on fake clocks and fake loads; no test uses a wall time or the live host load. The real-firmware paths (image and message-script loading, the AOT row, the ORG and PNO presets, the ARM boot and the six-phase loop) are covered by unit tests of their logic only and have never been run end to end. The first run on real images, on the owner's machine, is also the first test of those paths: expect to find a bug there, and check the exactness and load lines before reading any number.

## What is measured

| Part | Engines or tiers | Per pass or tick |
|---|---|---|
| SHARC ORG Core2, PNO Core2 | `interp`, `aot`, `uop` (tier 1), `uop-checked`, `uop-native` | wall and thread-CPU microseconds, steps |
| ARM0 six-phase tick loop, once per budget (`--budgets`, default 200000, 300000, 456000 instructions per tick) | `plain`, `predecode` (idle skipping, the `arm-lle-bench` loop); `noskip` (`Machine::run`) and `sb` (`run_sb_full`, tier 2) on the same loop without idle skipping; `sb-native` listed as unavailable | wall microseconds per tick |

`uop-checked` replays every pass on the interpreter and allocates: it contributes counters and the number of passes compared, never a time. ARM: `Machine` has no `sb` field until the seam lands, so the superblock tiers run through `run_sb_full`, which has no idle skipping. `noskip` and `sb` therefore run the identical loop and differ only in the driver; compare those two, not `sb` against `predecode`. Every tick of that loop executes its whole instruction budget. The `SbState` starts cold in every run, so its traces are built inside the first ticks: the tool also reports the p99 over the ticks in which no trace was built (the tier's steady state) and gates ARM G2 on that. `sb-native` stays unavailable while `NativeBackend::compile` returns `None` (it would measure tier 2).

Per engine the report gives mean, median, p99 and max per pass, each as median [min..max] over the runs; the steps per pass; the share of the 46.08 us pass budget (or the 1 ms tick); for uop engines the interpreter share of steps, `maintain_calls` and `smc` of the measured passes (G2); for ARM the share of ticks under 1 ms.

## Measurement discipline

1. **Exactness first.** Before any verdict every candidate is compared with its reference: the steps of every measured pass and the end state (data memory words and pc for SHARC; machine state hash and message digest for ARM). Pairs: `interp` vs `aot`, `uop`, `uop-native`; `noskip` vs `sb`; `plain` vs `predecode`. A mismatch, a row that did not return to its poll loop (or stop on its budget), runs of one engine that disagree with each other, or a run that failed for any reason other than being unavailable (a `uop-checked` difference, a boot failure, a panic) makes the group `EXACTNESS FAILED`: no timing is shown, no gate is evaluated, exit 3. An engine that was not compared (no reference row, or `uop-checked` on a core with peripheral models) is listed under `notes`; it has shown no exactness. Registers are not in the end-state hash; `uop-checked` compares those.
2. **Load.** The background CPU load is observed in three places: before the run, over an idle window before every run (this process asleep), and DURING every run (system CPU counters minus this process's own CPU time). A run is flagged at the higher of the idle and the during figure. Linux reads `/proc/stat` and `/proc/self/stat`, Windows `GetSystemTimes` and `GetProcessTimes`. An interval shorter than two CPU-seconds of system ticks cannot be resolved by the counters: that run is judged by the idle windows alone. Limit 10 % of all CPU time (`--load-limit`; ASSUMED, `arm_sb_ab.rs` used 25 %, which lets about eight busy threads through on a 32-thread host). **macOS has no counters here: the load is unknown and unknown counts as loaded, so the tool never gives a verdict there** (`--indicative` prints numbers).
3. **Refusal.** Above the limit before the start: no timing is taken (exit 4). Above it during or after: the timings are withheld, counters stay. `--indicative` prints the numbers marked INDICATIVE with no gate verdict.
4. **Alternation.** Runs go engine by engine in rounds, so drift hits all engines alike. Round 0 is discarded; each run also drops `--warmup` passes. Defaults (ASSUMED, from `lle_sharc_bench` and `arm_sb_ab`): 7 measured rounds, 300 passes, 16 warm-up passes.
5. **Bands and noise.** The figure compared is the median of the per-run medians; its band is min..max over runs. Two engines whose medians differ by less than the larger band width print `within noise` and no ratio. Gates use the stricter rule the design states: the whole min..max ranges must not overlap (`apart` / `overlap` in the gate line mean exactly that).
6. **Gates.** Counts (G2, K3) are evaluated by `tools/uop_gates.py` from `--uop-reports`; the tool runs it (`python`, `python3`, `uv run python`, the first whose `--version` succeeds) and keeps its exit status. The tool evaluates the wall-clock rows itself: SHARC G3 (uop at least x1.4 over AOT, ranges apart; ORG pass <= 115 us), G3-RT (pass <= 1.3 x 46.08 us), ARM G2 (`sb` at least x1.35 over `noskip` on the p99 tick, ranges apart) and ARM heavy tick (every tick of `sb` under 1 ms: the max of the worst run, p99 beside it). Thresholds are the design tables' numbers, ASSUMED decision thresholds, not measurements; the p99 tick as the "heavy tick" of ARM G2 is ASSUMED too.
7. **Not produced.** G1 (exactness: lockstep, fuzz, `exact_diff`) is not a timing gate and is run by the tests and `uop-checked`; K0 and the ARM G0 counters come from `arm-sb-bench`; K4 is not covered. This tool prints no verdict for them.

## Exit codes

0 report printed or a clean skip; 1 a gate FAILed (**with the default budgets, exit 1 is expected**: the design expects tier 2 to be marginal at 200,000 instructions per tick and to fail at 300,000 and 456,000, so those groups' heavy-tick and G2 gates are expected FAILs; read the groups, not the exit code, until you restrict `--budgets`) (`--strict`: any gate that is not PASS, including indicative and n/a ones, and `uop_gates.py` not run); 2 usage; 3 a part failed, a group is `EXACTNESS FAILED`, nothing was measured, or `uop_gates.py` ended with a status other than 0 or 1; 4 timings refused for host load. If several apply, 3 wins over 4 over 1.

## Implications

- One command produces the table, the JSON and the counter file for every gate that needs a clock; nothing is copied from the existing benches.
- A "faster" claim in a PR can quote this output, including its load line, bands, steps per pass and exactness line.

## Follow-ups

- The seam (`Machine.sb` honoured by `run_tick_idle`): then `sb` can run with idle skipping and `noskip` can go.
- ARM G3 (native tier) rows once `NativeBackend::compile` does something.
- Per-CPU load (the total-CPU figure hides one busy core on a many-core host), and pinning and priority from inside the tool.
- Point the tool at the unified engine tiers (`EngineTiers`, `nord-lle`) to time the whole engine instead of the cores.
- Real numbers from the owner's machine go into the design notes, not into this file.
