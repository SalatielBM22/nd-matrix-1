# FX racks on several cores

Issues #691 and #654. Code: `crates/nord-core/src/fx_pool/`, `crates/nord-core/src/engine/block.rs`. Decision: [D1103](../decisions/D1103-the-fx-jobs-of-a-block-can-run-on-worker-threads-off-by.md).

## What runs where

The block render ([effects-and-routing](effects-and-routing.md) section 2.11, D1097) has three stages. Only the second moves.

| Stage | Threads | Why |
|---|---|---|
| Generate (control work, seven layers) | audio thread | Organ B reads Organ A's wheels of the same frame |
| FX: seven `FxJob`s, one per layer rack | audio thread and workers | a job borrows one rack and its two columns |
| Mix (faders, rotary bus, shared reverb, master) | audio thread, frame order | float sums and the shared state keep their order |

The output is bit identical to one core: no rack reads another, and no sum changes order. The shared (GLOBAL) reverb stays in the mix stage.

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
| Waking | `Thread::unpark`, which signals and returns: at most one call per worker for each range of 64 frames (a system call only if the worker sleeps) |
| Waiting | the caller claims tasks itself, then spins (later yields) until the claimed ones are done. There is no time limit: a job cannot be taken back once started |
| Scheduling class | Linux: before it claims a job a worker copies the caller's policy and priority (`fx_pool/sched.rs`). If the caller is real-time and that is refused, the worker claims nothing |
| Float mode | a worker runs each job with the caller's flush-to-zero setting |
| Panic in a job | caught on the worker, raised again on the caller |
| Short ranges | under 32 frames the jobs run on the audio thread |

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
- Only the FX stage is shared, so the gain is bounded by its share of the block ([fx-worker-pool](../research/fx-worker-pool.md)).

## Acceptance

- [x] Same bits with and without workers (`a_pool_renders_the_one_core_output_bit_for_bit`, `fx_workers_do_not_change_the_hash`, standalone callback and plugin render tests).
- [ ] Measured on Windows and macOS, and in a DAW.
