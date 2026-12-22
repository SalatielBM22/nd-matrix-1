# FX racks on several cores: what it gains (issues #691, #654)

- **Checked:** 2026-12-22. Linux x86_64 KVM guest, 4 vCPUs (Intel Xeon, 2.1 GHz), release build.
- **Sources:** `ns4 bench --scenario <s> --blocks 2000 [--fx-workers N]`, 5 rounds with the four variants alternated; `main` @ `4ce76caf` against the same `main` merged with the block render (D1097) and this change. A temporary TSC timer around each stage of `engine/mix.rs` on `main` @ `8d0ed3bc`.
- **Question:** How much of a block can run in parallel, and what do worker threads gain?

## 1. Parallel share

`worst`, ms per 128-frame block, before the block render: seven layer racks 1.54 (0.21 to 0.26 each), layer generators 1.25, master bus 0.003, total 2.89. So about half of the block can be shared. With four threads the longest thread takes two racks, so the bound is near `2.89 - 1.54 + 0.45 = 1.8 ms`. In `typical` the racks are 0.99 of 1.43 ms.

## 2. Mean and p99

Median of 5 runs, ms per block, deadline 2.667 ms. `main` and `0 workers` are one core.

| Scenario | mean: main | 0 workers | 1 | 3 | p99: main | 0 workers | 1 | 3 | worst block: main | 3 |
|---|---|---|---|---|---|---|---|---|---|---|
| worst | 2.30 | 2.62 | 2.48 | 2.04 | 4.45 | 4.26 | 3.67 | 3.11 | 5.29 | 3.94 |
| typical | 1.03 | 0.90 | 0.81 | 0.79 | 1.71 | 1.33 | 1.30 | 1.17 | 2.62 | 7.13 |
| idle | 0.63 | 0.62 | 0.54 | 0.42 | 1.00 | 0.95 | 0.83 | 0.67 | 1.94 | 2.17 |
| release | 1.42 | 1.38 | 0.98 | 0.82 | 2.26 | 2.11 | 1.52 | 1.24 | 3.15 | 2.46 |
| worst-fw-chorus | 3.01 | 2.69 | 2.50 | 1.94 | 4.68 | 4.53 | 4.03 | 2.44 | 6.74 | 3.92 |
| worst-fw-spin | 3.00 | 3.22 | 2.46 | 2.06 | 4.27 | 4.38 | 3.28 | 2.60 | 6.70 | 4.11 |
| organ-bass | 0.98 | 0.92 | 0.90 | 0.78 | 1.59 | 1.56 | 1.44 | 1.08 | 2.03 | 1.72 |
| organ-bass-fast | 0.90 | 0.92 | 0.93 | 0.86 | 1.13 | 1.57 | 1.46 | 1.18 | 1.50 | 1.71 |
| organ-farfisa | 0.93 | 0.93 | 0.81 | 0.76 | 1.73 | 1.38 | 1.28 | 1.05 | 2.78 | 2.46 |

Spread of the 5 runs for `worst`: mean `main` 2.15 to 3.19, 3 workers 1.93 to 2.26; p99 `main` 3.18 to 5.72, 3 workers 2.53 to 3.28. The guest is shared and noisy: differences under about 15 % between two rows are not significant.

The output hash of every scenario is the same in all four variants. `render_hash` (one core path) is byte identical to `main` @ `e03305c3`.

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

## Implications

- 3 workers against `main`: mean 5 % to 36 % lower, p99 30 % to 48 % lower, except `organ-bass-fast` (p99 not better). `worst`: mean 11 %, p99 30 %.
- `worst` p99 (3.11 ms) is still **over** the deadline, so workers alone do not fix #691. `worst-fw-chorus` and `worst-fw-spin` are now just inside it (2.44 and 2.60 ms).
- One core (0 workers) does not differ from `main` by more than the noise (`worst` mean reads 14 % higher with overlapping ranges).

## Not measured

Windows, macOS, aarch64, a DAW, the standalone with an audio device, several plugin instances, buffers other than 128 frames, a host with 2 cores.

## Follow-ups

- The layer generators are now the larger serial part.
- Each range of 64 frames wakes the workers once (up to 3 wake-up calls); a longer block size would cut that.
- Balance: the racks are claimed in layer order; claiming the most expensive first could shorten the longest thread.
