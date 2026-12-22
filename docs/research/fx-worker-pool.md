# FX racks on several cores: what it gains (issues #691, #654)

- **Checked:** 2026-12-22. Linux x86_64 KVM guest, 4 vCPUs (Intel Xeon, 2.1 GHz), release build.
- **Sources:** `ns4 bench --scenario <s> --blocks 2000 [--fx-workers N]`, 5 rounds with the four variants alternated; `main` @ `e03305c3` against this change stacked on the block render (D1097). A temporary TSC timer around each stage of `engine/mix.rs` on `main` @ `8d0ed3bc`.
- **Question:** How much of a block can run in parallel, and what do worker threads gain?

## 1. Parallel share

`worst`, ms per 128-frame block, before the block render: seven layer racks 1.54 (0.21 to 0.26 each), layer generators 1.25, master bus 0.003, total 2.89. So about half of the block can be shared. With four threads the longest thread takes two racks, so the bound is near `2.89 - 1.54 + 0.45 = 1.8 ms`. In `typical` the racks are 0.99 of 1.43 ms.

## 2. Mean and p99

Median of 5 runs, ms per block, deadline 2.667 ms. `main` and `0 workers` are one core.

| Scenario | mean: main | 0 workers | 1 | 3 | p99: main | 0 workers | 1 | 3 |
|---|---|---|---|---|---|---|---|---|
| worst | 2.73 | 2.78 | 2.15 | 1.95 | 5.17 | 4.06 | 3.46 | 3.11 |
| typical | 1.23 | 1.20 | 0.99 | 0.84 | 2.03 | 1.95 | 1.55 | 1.39 |
| idle | 1.34 | 1.38 | 0.87 | 0.81 | 2.14 | 2.23 | 1.47 | 1.32 |
| release | 1.44 | 1.37 | 0.97 | 0.79 | 2.55 | 2.38 | 1.46 | 1.38 |
| worst-fw-chorus | 3.01 | 2.80 | 2.53 | 2.28 | 4.99 | 5.20 | 4.01 | 3.74 |
| worst-fw-spin | 3.49 | 3.29 | 2.71 | 2.34 | 5.63 | 5.52 | 4.50 | 3.70 |
| organ-bass | 1.33 | 1.26 | 1.08 | 0.96 | 1.94 | 2.01 | 1.70 | 1.79 |
| organ-bass-fast | 1.41 | 1.30 | 1.11 | 0.91 | 2.13 | 2.10 | 1.76 | 1.74 |
| organ-farfisa | 1.44 | 1.43 | 1.28 | 0.91 | 2.12 | 2.03 | 1.95 | 1.68 |

Spread of the 5 runs for `worst`: mean `main` 2.46 to 3.53, 3 workers 1.82 to 2.47; p99 `main` 3.67 to 6.87, 3 workers 2.95 to 4.15. The guest is shared and noisy: differences under about 15 % between two rows are not significant.

The output hash of every scenario is the same in all four variants. `render_hash` (one core path) is byte identical to `main`.

## Implications

- 3 workers cut the mean by 24 % to 45 % and the p99 by 8 % to 46 % against `main` (`worst`: 29 % and 40 %).
- The mean of `worst` is inside the deadline, its p99 (3.11 ms) is **not**. `worst-fw-chorus` and `worst-fw-spin` also miss it at p99. Workers alone do not fix #691.
- One core (0 workers) is unchanged within the noise.

## Not measured

Windows, macOS, aarch64, a DAW, the standalone with an audio device, several plugin instances, buffers other than 128 frames, a host with 2 cores.

## Follow-ups

- The layer generators are now the larger serial part.
- Balance: the racks are claimed in layer order; claiming the most expensive first could shorten the longest thread.
