//! One worker thread of the [`ThreadedBus`](super::ThreadedBus): the per-tick protocol that makes
//! the threaded run bit-identical to [`AudioBus::run_tick`](crate::runner::audio_bus::AudioBus::run_tick).
//!
//! Tick `t` of a worker `w` that owns a set of nodes (barrier points marked `[B1]` to `[B4]`):
//!
//! 1. `[B1]` wait for `gate > t`: the coordinator lets a tick start only when every worker has
//!    completed tick `t - depth` (bounded run-ahead; the early-stop boundary).
//! 2. `[B2]` wait for `done[p] >= t` of every other worker `p` that produces into a node of `w`:
//!    all entries of tick `t - 1` of every inbound ring are published.
//! 3. Route: for each owned node, pop the tick `t - 1` entry of each inbound route whose producer
//!    was due at `t - 1`, in route order, summing into one scratch block (the `to_node` of the
//!    single-thread bus), and append it to the node FIFO. The first tick of a run skips steps 2
//!    and 3: the previous run drained its last tick into the FIFOs when it ended
//!    ([`super::exchange::drain_tick`]), as `AudioBus::run_tick` does at the end of every tick.
//! 4. Pass: for each owned node due at `t` (`t % every == 0`), take `in_frames` frames from the
//!    FIFO (zero padded, underrun counted), run the pass, fold the levels, and push the output,
//!    times the route gain, into every outbound ring. `[B3]` a push waits while the ring is full.
//! 5. `[B4]` publish `done[w] = t + 1` (`Release`, after every push of the tick).
//!
//! Why this equals the single-thread tick: there, a tick runs all passes against the FIFOs as they
//! were at the end of tick `t - 1` and routes afterwards, so a pass never sees a frame of its own
//! tick. Here step 3 puts exactly the frames of ticks `<= t - 1` into the FIFO before step 4 and no
//! later ones (the ring entries are consumed one tick at a time, never ahead), the sums are taken
//! in route order on the same `f32` values, and every node is run by one thread only, so its
//! internal state evolves in the same order. Nothing in it reads a clock or a thread id.
use super::exchange::{route_in, run_pass, Stop};
use super::plan::{NodeSlot, Plan};
use super::sync::{Failure, Shared, Wait};
use super::telemetry::{ThreadStats, WaitStats};
use std::sync::atomic::Ordering;

/// What one worker needs besides its nodes: the wiring, the counters, its index and the tick the
/// run started at.
#[derive(Clone, Copy)]
struct Ctx<'a> {
    plan: &'a Plan,
    shared: &'a Shared,
    w: usize,
    start: u64,
}

/// One tick of the worker; `Ok(false)` when the run ended at the gate.
fn tick(
    cx: &Ctx,
    slots: &mut [&mut NodeSlot],
    t: u64,
    stats: &mut ThreadStats,
    waits: &mut WaitStats,
) -> Result<bool, Stop> {
    let Ctx {
        plan,
        shared,
        w,
        start,
    } = *cx;
    // [B1]
    match shared.wait(t, true, waits, |s| s.gate.load(Ordering::Acquire) > t) {
        Wait::Ready => {}
        Wait::Limit => return Ok(false),
        Wait::Bail => return Err(Stop::Bail),
    }
    if t > start {
        // [B2]
        let slack = plan.b2_slack();
        for &p in &plan.deps[w] {
            let ready = |s: &Shared| s.done[p].load(Ordering::Acquire) + slack >= t;
            if shared.wait(t, false, waits, ready) != Wait::Ready {
                return Err(Stop::Bail);
            }
        }
        for slot in slots.iter_mut() {
            route_in(plan, slot, t - 1)?;
        }
    }
    for slot in slots.iter_mut() {
        if t.is_multiple_of(plan.every[slot.index]) {
            run_pass(plan, shared, slot, t, stats, waits)?;
        }
    }
    // [B4]
    shared.done[w].store(t + 1, Ordering::Release);
    stats.ticks += 1;
    Ok(true)
}

/// Runs worker `w` from tick `start` until the run ends. Returns the failure of one of its nodes,
/// if any; a quiet exit (another thread failed first, or the run ended) returns `None`.
pub fn run_worker(
    plan: &Plan,
    shared: &Shared,
    w: usize,
    slots: &mut [&mut NodeSlot],
    start: u64,
    stats: &mut ThreadStats,
) -> Option<Failure> {
    let cx = Ctx {
        plan,
        shared,
        w,
        start,
    };
    let mut waits = WaitStats::default();
    let mut t = start;
    let out = loop {
        match tick(&cx, slots, t, stats, &mut waits) {
            Ok(true) => t += 1,
            Ok(false) | Err(Stop::Bail) => break None,
            Err(Stop::Fail(node, msg)) => {
                shared.fail(t);
                break Some(Failure { tick: t, node, msg });
            }
        }
    };
    stats.wait_ns += waits.ns;
    stats.stalls += waits.stalls;
    out
}

#[cfg(test)]
mod tests {
    use super::super::plan::fixtures::two_node_plan;
    use super::*;
    use crate::runner::audio_bus::{BusNode, Frame};

    #[test]
    fn one_worker_runs_the_ticks_up_to_the_gate_and_stops_at_the_limit() {
        let (plan, mut slots) = two_node_plan(1);
        let shared = Shared::new(1, 0, 3, 8);
        let mut refs: Vec<&mut NodeSlot> = slots.iter_mut().collect();
        let mut stats = ThreadStats::default();
        let f = run_worker(&plan, &shared, 0, &mut refs, 0, &mut stats);
        assert_eq!(f, None);
        assert_eq!((stats.ticks, stats.passes), (3, 6));
        assert_eq!(shared.done[0].load(Ordering::Relaxed), 3);
        // tick 0: the doubler saw silence (2 underruns), ticks 1 and 2 the counter frames
        assert_eq!(slots[1].underruns, 2);
        let mut host = Vec::new();
        for t in 0..3 {
            let mut acc = Vec::new();
            plan.edges[1].ring.pop_add(t, &mut acc).unwrap();
            host.extend(acc.iter().map(|f| f[0]));
        }
        assert_eq!(host, vec![0.0, 0.0, 2.0, 4.0, 6.0, 8.0]);
    }

    #[test]
    fn a_second_run_starts_from_the_drained_fifos_and_does_not_route_the_last_tick_twice() {
        let (plan, mut slots) = two_node_plan(1);
        let mut stats = ThreadStats::default();
        {
            let shared = Shared::new(1, 0, 3, 8);
            let mut refs: Vec<&mut NodeSlot> = slots.iter_mut().collect();
            assert_eq!(
                run_worker(&plan, &shared, 0, &mut refs, 0, &mut stats),
                None
            );
        }
        // the end of the run: the caller consumed the host entries, and tick 2's entry goes into
        // the doubler's FIFO
        for t in 0..3 {
            plan.edges[1].ring.pop_add(t, &mut Vec::new()).unwrap();
        }
        super::super::exchange::drain_tick(&plan, &mut slots[1], 2).unwrap();
        assert_eq!(slots[1].fifo.len(), 2);
        let shared = Shared::new(1, 3, 5, 8);
        let mut refs: Vec<&mut NodeSlot> = slots.iter_mut().collect();
        assert_eq!(
            run_worker(&plan, &shared, 0, &mut refs, 3, &mut stats),
            None
        );
        assert_eq!(
            slots[1].underruns, 2,
            "no new underrun: the FIFO was already filled"
        );
        assert_eq!(stats.ticks, 5);
    }

    #[test]
    fn a_failing_node_ends_the_worker_with_its_tick_and_the_single_thread_message() {
        struct Bad;
        impl BusNode for Bad {
            fn in_frames(&self) -> usize {
                0
            }
            fn run_pass(&mut self, _: &[Frame]) -> Result<Vec<Frame>, String> {
                Err("stuck".into())
            }
        }
        let (plan, mut slots) = two_node_plan(1);
        slots[0].node = Box::new(Bad);
        let shared = Shared::new(1, 0, 5, 8);
        let mut refs: Vec<&mut NodeSlot> = slots.iter_mut().collect();
        let mut stats = ThreadStats::default();
        let f = run_worker(&plan, &shared, 0, &mut refs, 0, &mut stats).unwrap();
        assert_eq!((f.tick, f.node), (0, 0));
        assert_eq!(f.msg, "tick 0 node 0: stuck");
        assert_eq!(shared.failed_at.load(Ordering::Relaxed), 0);
        assert_eq!(
            shared.done[0].load(Ordering::Relaxed),
            0,
            "tick 0 never completed"
        );
    }

    #[test]
    fn a_worker_waiting_on_a_producer_leaves_when_a_lower_tick_failed() {
        let (mut plan, mut slots) = two_node_plan(1);
        plan.deps = vec![vec![1]];
        let shared = Shared::new(2, 0, 9, 8);
        shared.fail(0);
        let mut refs: Vec<&mut NodeSlot> = slots.iter_mut().collect();
        let mut stats = ThreadStats::default();
        // tick 0 runs; tick 1 needs producer 1 to have completed tick 0, which never happens
        let f = run_worker(&plan, &shared, 0, &mut refs, 0, &mut stats);
        assert_eq!(f, None, "a quiet exit, not a failure of its own");
        assert_eq!((stats.ticks, stats.stalls), (1, 1));
    }
}
