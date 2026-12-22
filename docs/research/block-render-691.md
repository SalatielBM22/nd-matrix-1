# Block render with the FX racks as jobs (issue #691)

- **Checked:** 2026-12-22, `main` @ `8d0ed3bc`, 4 vCPU Intel Xeon x86_64 container, release build.
- **Sources:** `ns4 bench` (128 frame blocks), `render_hash`, `valgrind --tool=callgrind --blocks 400`, `ns4 bench --gui` on six factory programs (6 keys, 128 frames, 1500 blocks); `crates/nord-core/src/engine/{block,mix}.rs`.
- **Question:** What does rendering in blocks change, on one core?

## Output

Equal to `main`: the hashes of all nine `ns4 bench` scenarios and the SHA-256 of `render_hash`. `engine::block` tests render block lengths 1, 2, 3, 4, 5, 17, 63 and 64 bit for bit and run the jobs in reverse order.

## Cost on one core

| Scenario, `--blocks 1500`, median of 7 interleaved runs, ms per block | mean | p99 | instructions (`--blocks 400`) |
|---|---|---|---|
| worst | 2.84 to 2.74 | 3.84 to 3.31 | +0.1 % |
| typical | 1.36 to 1.31 | 1.88 to 1.72 | -0.2 % |
| idle | 1.39 to 1.36 | 1.82 to 2.09 | -0.3 % |

Factory programs, mean / p99, median of 5. The GUI bench renders frame by frame, so for this run only it was patched locally to call `process_block`; its output hashes stayed equal.

| Program | `main` | blocks |
|---|---|---|
| Horizon Whl | 1.58 / 2.15 | 1.54 / 2.03 |
| Gradient Whl | 1.98 / 2.74 | 1.95 / 2.62 |
| NS4 Palette | 1.20 / 1.81 | 1.19 / 1.39 |
| Boxxx | 1.43 / 1.84 | 1.40 / 1.82 |
| Grand Vibra Bs | 0.96 / 1.35 | 0.94 / 1.19 |
| Felt Soft Str | 1.12 / 1.58 | 1.11 / 1.52 |

## Implications

Blocks alone do the same work. The 1 to 3 % on mean time is within what this VM's noise allows, and p99 moves both ways. The gain has to come from running `FxJob`s on several cores, which this interface is for.

## Follow-ups

- The standalone and plugin callbacks still call `render_frame` (blocks of one); they need to hand over ranges split at MIDI events.
- Runtime-dispatched SIMD on the cabinet FIR ([simd-eval-691](simd-eval-691.md)), about 2 % of `idle`.
