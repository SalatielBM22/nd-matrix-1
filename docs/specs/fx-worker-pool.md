# Layers and FX racks on several cores

Issues #691 and #654. Code: `crates/nord-core/src/fx_pool/`, `crates/nord-core/src/engine/block.rs`, `crates/nord-core/src/engine/generate/`. Decision: [D1103](../decisions/D1103-the-fx-jobs-of-a-block-can-run-on-worker-threads-off-by.md), [D1201](../decisions/D1201-the-layers-of-a-block-are-generated-in-parallel.md).

## What runs where

The block render ([effects-and-routing](effects-and-routing.md) section 2.11, D1097) has three stages. The first two move, each with its own fork/join: all layers are generated before the first rack starts.

| Stage | Threads | Why |
|---|---|---|
| Generate: six `GenJob`s (Synth A, B, C, organ pair, Piano A, B) | audio thread and workers | a job borrows its layers, their columns and their own control state; organ A and B share a job because B reads A's wheels of the same frame |
| Master Clock, triple pedal age | audio thread, after the jobs | no layer reads them; a KB Sync reset is recorded per frame by the synth job and applied in frame order |
| FX: seven `FxJob`s, one per layer rack | audio thread and workers | a job borrows one rack and its two columns |
| Mix (faders, rotary bus, shared reverb, master) | audio thread, frame order | float sums and the shared state keep their order |

The output is bit identical to one core: no layer or rack reads another, and no sum changes order. What the jobs share (morph controllers, tempo, swell) is constant over a range. Layers share no mutable state; the lazily built tables (`OnceLock`) hold the same values whichever thread builds them, though a thread that loses that race waits once. The shared (GLOBAL) reverb stays in the mix stage.

## Switch

On by default on Windows and Linux, off on macOS. `NS4_FX_WORKERS` overrides it in the standalone app and in the plugin; `0` turns it off.

| Value | Workers besides the audio thread |
|---|---|
| unset | `auto` on Windows and Linux, 0 elsewhere |
| `0`, anything else | 0 (one core) |
| `1`, `2`, `3` | that many, at most `cores - 1` |
| `auto` | `min(cores - 1, 3)` |

`ns4 bench --fx-workers N` sets it for the benchmark, which stays on one core when the flag is absent.

## Real-time rules

| Concern | Handling |
|---|---|
| Thread creation and join | `FxPool::from_env`, never on the audio thread: standalone stream setup; plugin `initialize` and the spare engine builder |
| Allocation | none in `FxPool::run`; the job and the task slots live on the caller's stack |
| Locks | none on the audio path: tasks are claimed with compare-and-swap on one word (epoch, length, next index) |
| Waking | `Thread::unpark`, which signals and returns: at most one call per worker and stage for each range of 64 frames (a system call only if the worker sleeps) |
| Waiting | the caller claims tasks itself, then spins (later yields) until the claimed ones are done. There is no time limit: a job cannot be taken back once started |
| Scheduling class | Linux: before it claims a job a worker copies the caller's policy and priority (`fx_pool/sched.rs`). If the caller is real-time and that is refused, the worker claims nothing |
| Float mode | a worker runs each job with the caller's flush-to-zero setting |
| Panic in a job | caught on the worker, raised again on the caller; the engine keeps its handle to the pool, so the unwind joins no worker |
| Short ranges | under 32 frames the jobs of both stages run on the audio thread |

## Plugin hosts

- One pool per process (`FxPool::shared`), however many instances. The first instance sizes it.
- One engine uses it at a time. An instance that finds it busy renders that range on its own thread, without waiting.
- The last owner joins the threads, so a host can unload the library. Each instance keeps its own handle, so no engine drop on the audio thread is the last one.
- A plugin that is only scanned starts no thread.

## Single-core fallback

No pool: the setting turns it off (or is unset on macOS), the host has one core, or a thread cannot start. Also per range: the pool is busy, the range is short, or the workers are refused the caller's real-time class.

## Limits

- **A preempted worker delays the block.** The audio thread cannot take a job back once a worker started it. Windows: workers are raised like the callback thread (MMCSS `Pro Audio`, `priority.rs`). Linux: they follow the caller's class, which needs `RLIMIT_RTPRIO` or `CAP_SYS_NICE`; without that right (the `rtkit` case) every job runs on the audio thread, so there is no gain. A caller with `SCHED_RESET_ON_FORK` passes the flag on, and a worker without `CAP_SYS_NICE` may then stay real-time after the caller leaves it (not tested). Nice values are not copied. macOS: workers run at normal priority and do not join the audio workgroup, so the inversion is **not handled**. This is why macOS stays off by default.
- Workers compete with the host's own audio threads when the host already uses every core.
- **The worst block can grow and p99 did not reliably improve** on the measured host ([fx-worker-pool](../research/fx-worker-pool.md) sections 2 and 4).
- The mix stage stays on the audio thread, and each stage waits for its longest thread ([fx-worker-pool](../research/fx-worker-pool.md) section 6).

## Acceptance

- [x] Same bits as the frame by frame generator, with a delayed organ trigger, a KB Sync reset and morphs (`layer_jobs_render_the_frame_by_frame_generator_bit_for_bit`, `a_pool_renders_the_frame_by_frame_generator_bit_for_bit`).
- [x] Same bits with and without workers (`a_pool_renders_the_one_core_output_bit_for_bit`, `fx_workers_do_not_change_the_hash`, standalone callback and plugin render tests).
- [ ] Measured on Windows and macOS, and in a DAW.
