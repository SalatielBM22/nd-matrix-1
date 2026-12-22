# FX racks on several cores: what it gains (issues #691, #654)

- **Checked:** 2026-12-22. Linux x86_64 KVM guest, 4 vCPUs (Intel Xeon, 2.1 GHz), release build.
- **Sources:** `ns4 bench --scenario <s> --blocks 1500 [--fx-workers 3] [--paced]`, 5 rounds with the variants alternated; `main` @ `e32db565` against this change on the same `main`. `--paced` starts one block every 2.667 ms and sleeps in between, so waking a parked worker is timed. `main` has no `--paced`, so its build got the same sleep loop as a temporary patch. A temporary TSC timer around each stage of `engine/mix.rs` on `main` @ `8d0ed3bc`.
- **Question:** How much of a block can run in parallel, and what do worker threads gain?

## 1. Parallel share

`worst`, ms per 128-frame block, before the block render: seven layer racks 1.54 (0.21 to 0.26 each), layer generators 1.25, master bus 0.003, total 2.89. So about half of the block can be shared. With four threads the longest thread takes two racks, so the bound is near `2.89 - 1.54 + 0.45 = 1.8 ms`. In `typical` the racks are 0.99 of 1.43 ms.

## 2. Mean, p99 and worst block

Median of 5 runs, ms per block, deadline 2.667 ms. `main` and `0` workers are one core. `max` is the median of each run's worst block.

Back to back:

| Scenario | mean: main | 0 | 3 | p99: main | 0 | 3 | max: main | 0 | 3 |
|---|---|---|---|---|---|---|---|---|---|
| worst | 3.63 | 3.39 | 2.45 | 4.64 | 4.91 | 4.35 | 6.99 | 6.80 | 6.93 |
| typical | 1.17 | 1.28 | 1.01 | 1.64 | 1.66 | 2.08 | 2.61 | 2.38 | 3.46 |
| idle | 0.54 | 0.48 | 0.36 | 0.75 | 0.72 | 0.60 | 1.24 | 1.43 | 2.30 |
| release | 2.00 | 1.76 | 0.92 | 2.70 | 2.69 | 2.17 | 4.26 | 4.80 | 4.35 |
| worst-fw-chorus | 4.03 | 3.59 | 2.92 | 5.08 | 5.27 | 5.15 | 7.28 | 7.77 | 9.11 |
| worst-fw-spin | 4.22 | 4.52 | 2.86 | 5.79 | 5.62 | 5.02 | 8.52 | 7.78 | 9.13 |
| organ-bass | 1.16 | 1.08 | 1.05 | 1.69 | 1.54 | 2.37 | 3.50 | 2.08 | 4.69 |
| organ-bass-fast | 1.27 | 1.05 | 1.04 | 1.59 | 1.62 | 2.56 | 3.16 | 3.45 | 5.80 |
| organ-farfisa | 1.21 | 1.22 | 0.98 | 1.72 | 1.73 | 2.42 | 3.23 | 3.99 | 3.86 |

Paced:

| Scenario | mean: main | 0 | 3 | p99: main | 0 | 3 | max: main | 0 | 3 |
|---|---|---|---|---|---|---|---|---|---|
| worst | 4.04 | 3.76 | 2.81 | 5.32 | 4.71 | 5.19 | 8.59 | 6.89 | 8.77 |
| typical | 1.32 | 1.23 | 1.15 | 2.64 | 2.50 | 3.12 | 4.76 | 5.19 | 6.53 |
| idle | 0.67 | 0.58 | 0.60 | 2.01 | 1.63 | 2.24 | 5.25 | 4.39 | 6.92 |
| release | 2.24 | 2.10 | 1.19 | 3.31 | 4.18 | 3.47 | 5.66 | 6.80 | 6.34 |
| worst-fw-chorus | 3.82 | 4.10 | 2.79 | 5.49 | 5.53 | 5.24 | 7.14 | 8.58 | 8.79 |
| worst-fw-spin | 4.58 | 4.63 | 2.83 | 5.63 | 6.08 | 4.79 | 8.23 | 8.74 | 7.64 |
| organ-bass | 1.30 | 1.26 | 1.16 | 2.59 | 2.17 | 3.15 | 5.23 | 4.74 | 5.49 |
| organ-bass-fast | 1.30 | 1.28 | 1.17 | 2.69 | 2.57 | 3.20 | 6.43 | 4.98 | 7.42 |
| organ-farfisa | 1.35 | 1.37 | 1.18 | 2.23 | 2.70 | 3.10 | 4.77 | 7.03 | 7.66 |

The output hash of every scenario is the same in all variants and both modes. `render_hash` (one core path) is byte identical to `main` @ `e03305c3`.

**The host is not stable between sessions.** An earlier run of the same matrix (`main` @ `4ce76caf`, back to back) gave `worst` mean 2.30 to 2.04 and p99 4.45 to 3.11. Re-running `4ce76caf` beside `e32db565` today gave 3.44 and 3.28 for `worst`, so the host slowed down, not `main`. A third short run today (7 rounds) gave `worst` p99 5.02 to 3.90, `typical` 1.47 to 1.55, `organ-bass` 1.50 to 1.83. Steal time was 0.5 %. Only comparisons within one run mean anything, and p99 moves between runs.

## 3. Busy cores, and a real-time audio thread

Measured before #1098 and #1102 were merged. Four busy loops beside the bench, 3 runs of 1500 blocks, ms per block as `p99 (worst)` ranges.

| Case | Scenario | 0 workers | 3 workers |
|---|---|---|---|
| everything at normal priority | worst | 6.8 to 8.4 (10.7 to 13.2) | 2.7 to 7.0 (6.0 to 12.9) |
| | typical | 5.3 to 5.6 (5.6 to 10.1) | 1.2 to 1.8 (4.7 to 5.0) |
| bench thread `SCHED_FIFO`, workers not following | worst | 4.7 to 5.7 (58) | **7.2 to 7.4** (54 to 56) |
| | typical | 1.9 to 2.3 (37 to 56) | **4.5 to 5.8** (46 to **530**) |
| bench thread `SCHED_FIFO`, workers following (`fx_pool/sched.rs`) | worst | 3.8 to 5.0 (55 to 60) | 3.0 to 4.5 (54 to 56) |
| | typical | 1.4 to 2.0 (3 to 53) | 1.0 to 1.8 (42 to 53) |

A real-time caller waiting on normal priority workers is a priority inversion, and it showed. With the workers in the caller's class it is gone. The maxima near 55 ms appear with and without workers (`ASSUMED` to be Linux real-time throttling, `sched_rt_runtime_us` = 950000). The bench thread was raised from outside with `chrt -f -p 50` 0.15 s after start.

**Refused real time (the `rtkit` case).** The process has no right to real-time scheduling (`CAP_SYS_NICE` dropped, `RLIMIT_RTPRIO` 0), its audio thread is raised from outside, four busy loops run beside it. 3 runs, p99 in ms:

| Scenario | 0 workers | 3 workers, refusal ignored (before) | 3 workers, refused workers claim nothing |
|---|---|---|---|
| worst | 5.0 to 5.4 | 7.3 to 7.4 | 5.2 to 6.0 |
| typical | 1.7 to 2.2 | 4.5 to 5.3 | 2.1 to 2.3 |

## 4. The long worst blocks with workers

`typical`, 60,000 blocks each, a temporary timer around the caller's wait in `FxPool::run`:

| | blocks over 4 ms | of which the caller waited 4 ms or more for a worker |
|---|---|---|
| 0 workers | 15 | none |
| 3 workers | 15 | 4 (4.0, 4.3, 7.0 and 9.2 ms) |

A worker that claimed a rack and then lost its core holds the block until it runs again. Four threads on 4 shared vCPUs leave no spare core. The count of slow blocks is the same, but some of them are now the pool's doing. This is why the worst block can grow (`typical` 2.62 to 7.13 ms in the earlier run, median of each run's worst). `ASSUMED`: a host with a spare core would show it less.

## 5. Second run, block render and pool merged (2026-12-22)

`main` before the two changes (`d67a33824`) against the merged result, `ns4 bench --scenario <s> [--fx-workers 0|3] [--paced]`, default 2000 blocks, 7 rounds with the variants alternated. Same VM type (4 vCPUs). Median of 7 runs, ms per block.

| Mode | Scenario | mean: before | 0 | 3 | p99: before | 0 | 3 |
|---|---|---|---|---|---|---|---|
| back to back | worst | 2.16 | 2.13 | 1.51 | 2.71 | 2.74 | 2.10 |
| back to back | typical | 0.72 | 0.69 | 0.54 | 0.84 | 0.83 | 0.71 |
| paced | worst | 2.16 | 2.21 | 1.63 | 2.49 | 3.42 | 2.53 |
| paced | typical | 0.72 | 0.79 | 0.63 | 0.91 | 1.32 | 1.12 |

Output hashes were the same in all variants. With workers the mean is lower in all four rows and p99 is lower back to back. Paced p99 with workers is not better than before the changes. The host differs between sessions, so these numbers do not compare with section 2.

## Implications

- **Mean:** lower with workers in every scenario, both modes: `worst` 33 % back to back and 30 % paced.
- **p99: no reliable gain.** `worst` is 6 % lower back to back and 2 % lower paced in this run (30 % in the earlier one). `typical` and the organ scenarios are **worse** (up to 61 % back to back, 39 % paced).
- **Worst block:** no better, often worse (section 4).
- `worst` misses the deadline with and without workers, so this change does not fix #691 on this host.
- The owner turned it on by default on Windows and Linux on 2026-12-22 with these limits known. A host with dedicated cores and Windows are still to be measured; `NS4_FX_WORKERS=0` turns it off.

## Not measured

A host with dedicated cores, Windows, macOS, aarch64, a DAW, the standalone with an audio device, several plugin instances, buffers other than 128 frames, a host with 2 cores.

## Follow-ups

- The layer generators are now the larger serial part.
- Each range of 64 frames wakes the workers once (up to 3 wake-up calls); a longer block size would cut that.
- Balance: the racks are claimed in layer order; claiming the most expensive first could shorten the longest thread.

## 6. Layers generated in parallel (2026-12-22)

- **Checked:** 2026-12-22, Linux x86_64 guest, 4 vCPUs, release build.
- **Sources:** `main` @ `667382ef` (FX racks on the pool, layers on one thread) against the change that runs the layer jobs on the same pool (two fork/joins per range of 64 frames). `ns4 bench --scenario <s> --blocks 3000 --fx-workers <0|3> [--paced]`, variants alternated. A temporary patch on both builds added a block length setting and counted late blocks (block time over its audio duration).
- **Question:** What do the layer jobs gain, and what does the second wake-up per range cost?

128 frame blocks (deadline 2.667 ms), median of 7 runs back to back and 5 paced, ms per block and late blocks in %. `3 workers` is the default on 4 cores.

| Mode | Scenario | Workers | mean: main | new | p99: main | new | late %: main | new |
|---|---|---|---|---|---|---|---|---|
| back to back | worst | 0 | 4.70 | 4.87 | 6.83 | 6.95 | 100 | 100 |
| back to back | worst | 3 | 3.20 | 1.78 | 5.68 | 3.26 | 65.0 | 1.7 |
| back to back | typical | 0 | 1.47 | 1.61 | 2.34 | 2.30 | 0.4 | 0.2 |
| back to back | typical | 3 | 1.19 | 0.90 | 2.36 | 1.26 | 0.7 | 0.2 |
| back to back | idle | 3 | 0.56 | 0.52 | 0.93 | 0.73 | 0.0 | 0.0 |
| paced | worst | 0 | 4.90 | 5.06 | 6.77 | 6.82 | 100 | 100 |
| paced | worst | 3 | 3.61 | 2.12 | 6.09 | 4.75 | 92.3 | 7.3 |
| paced | typical | 3 | 1.42 | 1.11 | 3.57 | 3.12 | 2.2 | 1.7 |
| paced | idle | 3 | 0.77 | 0.69 | 2.45 | 2.39 | 0.8 | 0.8 |

With 0 workers the two builds differ by noise: a repeat (9 runs, back to back) gave `worst` 5.24 to 4.88 and `typical` 1.66 to 1.51.

Block length around the 32 frame threshold, `worst`, 3 workers, paced, median of 5:

| Frames | Deadline ms | mean: main | new | p99: main | new | late %: main | new |
|---|---|---|---|---|---|---|---|
| 16 | 0.33 | 0.75 | 0.54 | 1.02 | 1.05 | 100 | 100 |
| 31 | 0.65 | 1.17 | 1.13 | 1.80 | 1.74 | 100 | 100 |
| 32 | 0.67 | 1.01 | 0.57 | 2.07 | 0.83 | 98.1 | 5.0 |
| 48 | 1.00 | 1.38 | 0.80 | 2.69 | 2.04 | 86.6 | 5.3 |
| 64 | 1.33 | 1.71 | 1.07 | 3.00 | 3.07 | 85.6 | 5.8 |
| 96 | 2.00 | 2.63 | 1.61 | 4.86 | 3.47 | 85.8 | 5.6 |
| 256 | 5.33 | 6.58 | 3.96 | 11.04 | 7.73 | 79.7 | 5.5 |

Under 32 frames both builds stay on one thread, so the 16 frame difference is noise (a repeat of 7 runs gave 0.62 to 0.71). The output hash was the same in every pair.

### Implications

- **`worst`, 128 frames:** the mean falls by 1.42 ms back to back and 1.49 ms paced, more than half of the deadline. Late blocks fall from 65 % to 1.7 % and from 92 % to 7 %.
- The second wake-up does not show a net loss at 32 frames in `worst` or `typical`, so both stages keep the same threshold.
- The gain at 32 frames says the threshold could be lower. Not tried.
- This host is about twice as slow as the one that measured 2.21 ms for one thread, so compare only within a run. Windows, macOS, a DAW and a host with dedicated cores are not measured.
