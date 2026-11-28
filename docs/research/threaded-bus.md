# Threaded audio bus: which core sits on which thread and where the barriers are

Checked: 2026-11-28
Sources: `crates/nord-sharc/src/runner/{audio_bus,audio_bus_node,audio_bus_sy,lle_system}.rs` (the single-thread bus and its nodes), `runner/pass_sched/sched.rs` (the threaded pass scheduler, spin barrier per tick, no frames), [sharc-lle-realtime](sharc-lle-realtime.md) (per-core pass times, "three-core need 8.1 budget periods", about 30 budget periods of host CPU for eight cores), [sharc-audio-bus](sharc-audio-bus.md) (bus model, D247), bean `ns4-lle4` ("frame exchange inside the threaded scheduler" listed as not done), `docs/specs/lle-engine.md`; new code `runner/threaded_bus/`.
Question: how can the eight SHARC cores (and the test doubles of the bus) run on separate host threads while the host buffer, the underrun counters and the level statistics stay **bit-identical** to `AudioBus::run_tick` whatever the thread timing, with no lock and no allocation per tick?

## 1. What the single-thread tick is, precisely

`AudioBus::run_tick` at tick `t`:

1. For each node `i` in index order with `t % every_i == 0`: pop `in_frames` frames from FIFO `i` (zero pad, `underruns[i] += 1` per missing frame), `run_pass`, fold the input and output `Level`, keep the output in `produced[i]`.
2. For each route in route order whose source ran: `acc[k] += gain * out[k]` into `to_node[dest]` or `to_host` (`acc` grows with zeros to the longest contributor of that tick).
3. Append every `to_node[d]` to FIFO `d`, append `to_host` to the host buffer, `tick += 1`.

Two facts make it parallel without changing the result:

| Fact | Consequence |
|---|---|
| Step 2 runs after every pass of the tick, so a pass at tick `t` sees only frames of ticks `<= t - 1` (the documented one-pass latency per hop, `audio_bus.rs` module doc) | the passes of one tick do not depend on each other: any order, any thread |
| A node's state (its `Core`, FIFO position, counters) is touched only by its own pass and its own input pop | one thread per node needs no lock; moving a node to another thread between ticks is the only hand-over |

What is **not** order free: the `f32` sums of step 2 (route order, `0.0 + g1 x1 + g2 x2`), the FIFO order of frames, and the order of the ticks of one node. The design keeps exactly those.

`pass_sched` already runs one thread per `PassJob` with a spin barrier, but nodes there never exchange frames (the benchmark feeds each core its own script). The bus ran on one thread (`lle_system`, `LleEngine`), so the sum of all cores, about 30 budget periods, was serial.

## 2. Which core sits on which thread

`ThreadedBus` takes a `Placement`; the result does not depend on it (tests run 1..7 threads and explicit groups against the single-thread bus). Default: one thread per node (`PerNode`), which is the one-thread-per-chip-core layout of `pass_sched`. With fewer host cores, `Placement::balanced(weights, n)` packs by host time per tick (pass time divided by `every()`), longest first onto the least loaded thread, ties by index.

ASSUMED weights (the **first-benchmark** pass times of `sharc-lle-realtime.md`, interpreter and AOT v1 mix, now out of date, see the floor note below; not measured together; ORG Core1 is taken equal to ORG Core2, SY and SMP equal to PNO Core1; FX cores run every 2nd tick so they count half): ORG1 350, ORG2 368, PNO1 74, PNO2 333, FX1 91, FX2 94, SY 74, SMP 74 us per tick, 1 458 us in all (31.6 budget periods of 46.08 us). Result of the packing (computed with the same greedy rule as `Placement::balanced`):

| Threads | Busiest thread us/tick | x budget | Speedup bound (sum / busiest) | Groups |
|---:|---:|---:|---:|---|
| 8 | 368 | 8.0 | 3.96 | one core each |
| 4 | 407 | 8.8 | 3.58 | ORG2 / ORG1 / PNO2 + SMP / FX2 + FX1 + PNO1 + SY |
| 3 | 515 | 11.2 | 2.83 | ORG2 + PNO1 / ORG1 + FX1 + SMP / PNO2 + FX2 + SY |
| 2 | 757 | 16.4 | 1.93 | ORG2 + FX2 + FX1 + PNO1 + SY / ORG1 + PNO2 + SMP |
| 1 | 1 458 | 31.6 | 1.00 | all |

This is the arithmetic of the assumed weights, not a measurement. It shows what threading the bus can and cannot do: it removes the serial **sum** (31.6 to 8.0 periods with 8 threads) but the slowest core stays the floor. With the weights above that floor is about 8 periods; the later lowering rounds of the same research note (`sharc-lle-realtime.md`, "Bounded redesign experiment" and "Lowering v2") measured ORG Core2 exact at x3.5 (median of 7 interleaved runs, 158.9 to 164.4 us, fast-f32 x2.93, min of 7) and PNO Core2 AOT at x2.9 (loaded host), PNO Core1 x1.3 to x1.5. Those are EMPIRICAL there; carried here they are ASSUMED to hold for a core inside the bus (not re-measured with the threads running), and they are far above 1 whichever set is used, so **real time is still NO-GO** ([sharc-lle-realtime](sharc-lle-realtime.md)); the table is kept as the packing method, its absolute microseconds are not current; this change makes the exchange correct and deterministic on threads so the speedup can be measured and the faster-core work lands on a working scheduler.

## 3. Hop granularity and the barrier points

One hop = one tick = one pass period of the tone chips (2 frames). A tone, SY or SMP node runs every tick; an FX node (4 frames in and out) every 2nd tick (`FX_EVERY`, `lle_system.rs`). The unit of exchange is one **entry** per route per tick in which the producer ran: the producer's output times the route gain, in a pre-allocated SPSC ring of `depth + 1` slots of `slot_frames` frames (`runner/threaded_bus/ring.rs`). Worker `w` at tick `t` (`worker.rs`):

| Point | Rule | Why it is needed |
|---|---|---|
| B1 gate | start tick `t` only when `gate > t`; the calling thread publishes `gate = min(done) + depth` | bounded run-ahead; also the only place a stop request cuts the run, so every worker ends on the same tick |
| B2 producers | wait `done[p] >= t` for every other worker `p` that produces into a node of `w` | all ring entries of tick `t - 1` are published (`done` is stored with `Release` after every push of the tick, read with `Acquire`) |
| route | each owned node pops the tick `t - 1` entry of each inbound route whose producer was due at `t - 1`, in route order, into one scratch block, then appends it to its FIFO. The first tick of a run skips this, and the **end of a run** does it for the last tick (`drain_tick`, calling thread, all workers joined) | the single-thread step 2 and 3 for tick `t - 1`; a pass at `t` therefore sees ticks `<= t - 1` and never a later one even when a producer runs ahead (entries are consumed one tick at a time). The drain makes the node FIFOs equal to those of `AudioBus` whenever no run is active, so `queued` and `push_input` between runs and after an early stop match (review finding B1 of PR 715: before the drain the last tick stayed in the rings and a push landed before it) |
| pass | each owned node due at `t` pops its input (zero pad, underrun), runs, folds levels, pushes `gain * out` into each outbound ring | step 1 and the product of step 2; the sum is taken by the consumer, in route order, on the same `f32` products, so every sample is the same IEEE sequence of operations |
| B3 ring room | a push waits while the ring is full | backpressure; with `depth + 1` slots the gate alone prevents it, the wait is the safety net |
| B4 epoch | `done[w] = t + 1` | publishes the tick |

The calling thread is the consumer of the host routes: it waits for `min(done) > t`, sums the host entries of tick `t` in route order, appends them to the host buffer, then raises the gate. The bus is not a global barrier: a fast thread may be up to `depth` ticks ahead of the slowest one (the 2:1 rate of tone and FX chips is absorbed), and `depth = 1` degenerates to one barrier per tick.

**Equality argument.** For tick `t` and node `i`: its FIFO content before the pass equals the single-thread FIFO because (a) the entries appended are the sums of the same products in the same route order for the same ticks, (b) they are appended in tick order, and (c) the pass of tick `t` runs after the append of tick `t - 1`, which B2 guarantees has all inputs. Its `Core` state follows by induction over ticks (same input, same order, one thread). Host samples are sums of the same products in route order, appended in tick order. Levels and underruns are per node, in tick order. Test evidence: `threaded_bus/tests.rs` compares host bit patterns, underruns, levels and `digest` for 1, 2, 3, 4, 7 threads and per-node threads over 1 500 ticks with random sleep/yield jitter per pass, depth 1, 2, 4, 16, runs split in chunks, three explicit placements, 30 000 ticks, 20 short runs with changing placement, start-up fill, and real `CoreNode`s with an SDRAM-window sink; `tests_between_runs.rs` compares `queued` and `push_input` between chunked runs (the repro of finding B1: FX1 = node 4, 3 threads, depth 2, `run(10)`, push, `run(40)`) and after an early stop, and fails on the pre-drain code (4 tests, checked by restoring it). `tests_mutants.rs` commits the two deliberate bugs as tests: `plan::Mutation::ReverseRoutes` (inbound routes summed in reverse order) must change the digest, `ShortProducerWait` (barrier B2 one tick short) must end in an `internal` error or a different digest within 8 jittered runs, and the unmutated runs must equal the single-thread digest. The module has 59 tests at this revision (`cargo test -p nord-sharc --lib threaded_bus`).

**Deadlock freedom.** The slowest worker (`done = min`) is never blocked: the gate is `min + depth > min`, every producer has `done >= min`, and a ring holds the at most two outstanding entries it can have then. Feedback loops (FX2 to MOD to FX1 to FX2 is in the test graph) need no special case because the hop already costs a tick: both ends wait for `done >= t`, which both have. A same-thread producer and consumer never wait on themselves because each worker routes in (frees slots) before it passes (fills them).

## 4. Failure, panic and stop

| Event | Behaviour | Test |
|---|---|---|
| node returns `Err` | the worker records `(tick, node)`, lowers `failed_at`, exits; workers stop at ticks above `failed_at`, still run ticks up to it; the run returns the lowest `(tick, node)` failure with the single-thread message `tick T node I: ...`, and the host buffer holds exactly the ticks before it, as the single-thread bus leaves it | `a_node_error_is_the_single_thread_error_and_the_host_is_the_prefix_before_it` (two failures at different ticks and threads, 1/2/7 threads, 5 jitter seeds) |
| node panics | `catch_unwind` around each pass turns it into the same failure with `panicked: <text>`; a panic outside a pass (a bug) raises `abort`, which ends every wait | `a_node_panic_is_an_error_that_names_the_node_and_never_hangs` (60 s guard), first and last tick |
| early stop | `StopHandle::stop` from any thread; the calling thread freezes the gate as the new end, the workers finish exactly the ticks below it; the bus equals the single-thread bus after that many ticks and can run on (`clear`) | `a_stop_request_ends_the_run_at_a_consistent_tick_boundary` |
| after a failure | the bus is poisoned and refuses further runs (node and FIFO state past the failed tick is undefined) | same tests |
| shutdown | workers are scoped threads joined at the end of `run`; there is nothing to leak or drop-hang; a run with no nodes or zero ticks is a no-op | `construction_rejects_...` |
| a pass that never returns | not recoverable (a blocking call in a node); `pass_sched` has the same limit | not covered |

Nothing is reported from thread timing: the failing tick and node are the minimum over all threads, so two runs of the same graph give the same error text.

## 5. Cost and limits of the exchange

* No `Mutex`, channel or heap allocation in a tick of the scheduler: rings, FIFOs and scratch blocks are sized at construction (`Config::{depth, slot_frames, fifo_frames}`, ASSUMED defaults 4, 16, 1024); a pass that produces more than `slot_frames` frames or a FIFO that fills up is a named error, not an allocation. The host buffer `Vec` grows amortised on the calling thread.
* The `Vec<Frame>` that `BusNode::run_pass` returns is allocated by the node (`CoreNode::run_pass` builds it from `OutTap::read`). It is outside the scheduler but is a per-pass allocation on the audio path; a real-time driver needs `run_pass_into(&mut Vec<Frame>)` on the trait (follow-up).
* Telemetry per thread (`RunTelemetry`, `ThreadStats`): busy ns (inside passes), wait ns and number of waits that blocked (only blocked waits read the clock), passes, ticks, plus the wall time and the calling thread's wait. Derived: `speedup_vs(serial_wall_ns)`, `ideal_speedup()` (sum busy / busiest busy), `parallelism()`, `efficiency()`. Wall-clock values never enter `digest`, which covers only host bit patterns, underruns and levels.
* Waits spin 2^10 times, then `yield_now` (ASSUMED, as the `pass_sched` constant; timing only). With more threads than host cores the yield hands the core over; the module tests also pass pinned to 1 core and to 2 cores (`taskset -c 0`, `-c 0,1`).
* Nodes must be `Send` (`CoreNode`, `SyNode` are: asserted in a test). `every()` and `in_frames()` are read once. ARM messages are posted between runs (`post` delegates to the node); posting while a run is active needs a per-node message ring (follow-up).

## Implications

* The audio bus no longer forces all chips onto one thread: `ThreadedBus` is a drop-in for `AudioBus` in the engine (same routes, same host buffer, same digest) once `build_node` returns `Box<dyn BusNode + Send>` (a one-line change in `lle_system.rs`, left to the lle4-audio lane to avoid a conflict).
* The speedup bound at 8 threads is 3.96 with the assumed weights, set by the sum over the slowest core; the real-time floor is unchanged (about 8 periods on the first benchmark, x3.5 on the later ORG Core2 build, ASSUMED to carry over to a core inside the bus; either is above 1). Closing it needs faster cores (`ns4-lle3` follow-ups, sharc-perf and sharc-native lanes), not more threads.
* The gate tool can take `RunTelemetry` of a threaded run and the wall time of the single-thread run to report the speedup and where the threads wait.

## Follow-ups

1. `lle_system::build_node` / `wrap_node` return `Box<dyn BusNode + Send>`; `LleEngine` choose `ThreadedBus` through a flag (lle4-audio, lle-wire lanes).
2. A gate binary: run `lle_sharc_bus` graphs on real images with `Placement::balanced` and print `RunTelemetry` next to the single-thread `node_ns` (needs the local images; not run here).
3. `BusNode::run_pass_into` to remove the per-pass `Vec` from the audio path; a host-output SPSC ring and persistent worker threads for a live driver; a per-node message ring for `post` during a run.
4. Measure the `SPINS` constant and the `depth` default on an oversubscribed host with real cores.
5. `Config::fifo_frames` (1024) is a hard error here while `AudioBus` FIFOs are unbounded: check the real `lle_system` wiring before swapping. The `Send` bound of `build_node` / `LleEngine` against the uop-native nodes (PR 712) is open.
6. Not covered by a test: the coordinator `abort` path after an internal host-route error, a failed worker spawn, and a panic inside `thread::scope` outside a worker (no abort guard there; a panic in the coordinator loop would leave the workers waiting until the scope unwinds). Review finding minor 2.
