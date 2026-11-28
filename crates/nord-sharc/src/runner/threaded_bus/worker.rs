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
//!    single-thread bus), and append it to the node FIFO.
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
use super::plan::{NodeSlot, Plan};
use super::ring::{PopErr, Push};
use super::sync::{Failure, Shared, Wait};
use super::telemetry::{ThreadStats, WaitStats};
use std::any::Any;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::Ordering;
use std::time::Instant;

/// How a step ended without finishing.
enum Stop {
    /// Another thread failed first or the run ended: leave quietly.
    Bail,
    /// This node failed.
    Fail(usize, String),
}

/// The text of a panic payload.
pub fn panic_text(payload: &(dyn Any + Send)) -> String {
    if let Some(s) = payload.downcast_ref::<&str>() {
        (*s).to_string()
    } else if let Some(s) = payload.downcast_ref::<String>() {
        s.clone()
    } else {
        "a panic without a text payload".to_string()
    }
}

/// Step 3 for one node: the entries of `tick` into its FIFO.
fn route_in(plan: &Plan, slot: &mut NodeSlot, tick: u64) -> Result<(), Stop> {
    slot.acc.clear();
    for &e in &slot.inputs {
        let edge = &plan.edges[e];
        if !tick.is_multiple_of(plan.every[edge.from]) {
            continue;
        }
        edge.ring.pop_add(tick, &mut slot.acc).map_err(|err| {
            let what = match err {
                PopErr::Empty => "no entry published".to_string(),
                PopErr::Tick { found } => format!("entry of tick {found}"),
            };
            Stop::Fail(
                slot.index,
                format!(
                    "internal: route {e} (node {} to {}) expected tick {tick}, {what}",
                    edge.from, slot.index
                ),
            )
        })?;
    }
    if !slot.fifo.push_slice(&slot.acc) {
        return Err(Stop::Fail(
            slot.index,
            format!(
                "input FIFO of node {} overflows ({} queued, {} arriving; Config::fifo_frames)",
                slot.index,
                slot.fifo.len(),
                slot.acc.len()
            ),
        ));
    }
    Ok(())
}

/// Step 4 for one due node: input, pass, levels, pushes.
fn run_pass(
    plan: &Plan,
    shared: &Shared,
    slot: &mut NodeSlot,
    tick: u64,
    stats: &mut ThreadStats,
    waits: &mut WaitStats,
) -> Result<(), Stop> {
    let t0 = Instant::now();
    slot.input.clear();
    while slot.input.len() < slot.in_frames {
        match slot.fifo.pop() {
            Some(f) => slot.input.push(f),
            None => {
                slot.input.push([0.0; 2]);
                slot.underruns += 1;
            }
        }
    }
    let ran = catch_unwind(AssertUnwindSafe(|| slot.node.run_pass(&slot.input)));
    let out = match ran {
        Ok(Ok(out)) => out,
        Ok(Err(e)) => {
            return Err(Stop::Fail(
                slot.index,
                format!("tick {tick} node {}: {e}", slot.index),
            ))
        }
        Err(p) => {
            let msg = format!(
                "tick {tick} node {}: panicked: {}",
                slot.index,
                panic_text(p.as_ref())
            );
            return Err(Stop::Fail(slot.index, msg));
        }
    };
    slot.levels.input.add(&slot.input, tick);
    slot.levels.output.add(&out, tick);
    let ns = t0.elapsed().as_nanos() as u64;
    slot.ns += ns;
    stats.busy_ns += ns;
    stats.passes += 1;
    for &e in &slot.outputs {
        let edge = &plan.edges[e];
        loop {
            match edge.ring.try_push(tick, &out, edge.gain) {
                Push::Done => break,
                Push::TooLong => {
                    return Err(Stop::Fail(
                        slot.index,
                        format!(
                            "tick {tick} node {}: pass produced {} frames, a ring slot holds {} (Config::slot_frames)",
                            slot.index,
                            out.len(),
                            edge.ring.slot_frames()
                        ),
                    ))
                }
                Push::Full => {
                    // [B3]
                    if shared.wait(tick, false, waits, |_| edge.ring.has_room()) != Wait::Ready {
                        return Err(Stop::Bail);
                    }
                }
            }
        }
    }
    Ok(())
}

/// One tick of the worker; `Ok(false)` when the run ended at the gate.
fn tick(
    plan: &Plan,
    shared: &Shared,
    w: usize,
    slots: &mut [&mut NodeSlot],
    t: u64,
    stats: &mut ThreadStats,
    waits: &mut WaitStats,
) -> Result<bool, Stop> {
    // [B1]
    match shared.wait(t, true, waits, |s| s.gate.load(Ordering::Acquire) > t) {
        Wait::Ready => {}
        Wait::Limit => return Ok(false),
        Wait::Bail => return Err(Stop::Bail),
    }
    if t > 0 {
        // [B2]
        for &p in &plan.deps[w] {
            if shared.wait(t, false, waits, |s| s.done[p].load(Ordering::Acquire) >= t)
                != Wait::Ready
            {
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
    let mut waits = WaitStats::default();
    let mut t = start;
    let out = loop {
        match tick(plan, shared, w, slots, t, stats, &mut waits) {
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
    use super::super::fifo::FrameFifo;
    use super::super::plan::Edge;
    use super::super::ring::FrameRing;
    use super::*;
    use crate::runner::audio_bus::tests::{Counter, Doubler};
    use crate::runner::audio_bus::{BusNode, Dest, Frame, NodeLevels};

    /// A plan of two nodes (counter 0 -> doubler 1 -> host) and their slots.
    fn two_node_plan(every1: u32) -> (Plan, Vec<NodeSlot>) {
        let edges = vec![
            Edge {
                from: 0,
                to: Dest::Node(1),
                gain: 1.0,
                ring: FrameRing::new(3, 4),
            },
            Edge {
                from: 1,
                to: Dest::Host,
                gain: 1.0,
                ring: FrameRing::new(3, 4),
            },
        ];
        let mk = |i: usize, node: Box<dyn BusNode + Send>, inputs, outputs| NodeSlot {
            index: i,
            in_frames: node.in_frames(),
            node,
            fifo: FrameFifo::new(16),
            acc: Vec::with_capacity(4),
            input: Vec::with_capacity(4),
            inputs,
            outputs,
            underruns: 0,
            levels: NodeLevels::default(),
            ns: 0,
        };
        let slots = vec![
            mk(
                0,
                Box::new(Counter {
                    n: 0.0,
                    frames: 2,
                    every: 1,
                }),
                vec![],
                vec![0],
            ),
            mk(
                1,
                Box::new(Doubler {
                    frames: 2,
                    every: every1,
                }),
                vec![0],
                vec![1],
            ),
        ];
        let plan = Plan {
            edges,
            every: vec![1, u64::from(every1)],
            deps: vec![vec![]],
        };
        (plan, slots)
    }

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
    fn a_panicking_node_becomes_a_failure_and_an_oversized_pass_names_the_config() {
        struct Boom;
        impl BusNode for Boom {
            fn in_frames(&self) -> usize {
                0
            }
            fn run_pass(&mut self, _: &[Frame]) -> Result<Vec<Frame>, String> {
                panic!("kaboom")
            }
        }
        let (plan, mut slots) = two_node_plan(1);
        slots[0].node = Box::new(Boom);
        let shared = Shared::new(1, 0, 5, 8);
        let mut refs: Vec<&mut NodeSlot> = slots.iter_mut().collect();
        let f = run_worker(&plan, &shared, 0, &mut refs, 0, &mut ThreadStats::default()).unwrap();
        assert!(
            f.msg.contains("tick 0 node 0: panicked: kaboom"),
            "{}",
            f.msg
        );

        let (plan, mut slots) = two_node_plan(1);
        slots[0].node = Box::new(Counter {
            n: 0.0,
            frames: 9,
            every: 1,
        });
        let shared = Shared::new(1, 0, 5, 8);
        let mut refs: Vec<&mut NodeSlot> = slots.iter_mut().collect();
        let f = run_worker(&plan, &shared, 0, &mut refs, 0, &mut ThreadStats::default()).unwrap();
        assert!(f.msg.contains("slot_frames"), "{}", f.msg);
    }

    #[test]
    fn a_fifo_that_cannot_take_the_arriving_frames_is_a_named_failure() {
        let (plan, mut slots) = two_node_plan(1);
        slots[1].fifo = FrameFifo::new(1);
        let shared = Shared::new(1, 0, 5, 8);
        let mut refs: Vec<&mut NodeSlot> = slots.iter_mut().collect();
        let f = run_worker(&plan, &shared, 0, &mut refs, 0, &mut ThreadStats::default()).unwrap();
        assert_eq!((f.tick, f.node), (1, 1));
        assert!(f.msg.contains("fifo_frames"), "{}", f.msg);
    }

    #[test]
    fn a_wrong_ring_tick_is_reported_not_summed() {
        let (plan, mut slots) = two_node_plan(1);
        // an entry of tick 5 where tick 0 is expected
        plan.edges[0].ring.try_push(5, &[[1.0, 1.0]], 1.0);
        let shared = Shared::new(1, 1, 9, 8);
        let mut refs: Vec<&mut NodeSlot> = slots.iter_mut().collect();
        let f = run_worker(&plan, &shared, 0, &mut refs, 1, &mut ThreadStats::default()).unwrap();
        assert!(
            f.msg.contains("internal") && f.msg.contains("tick 5"),
            "{}",
            f.msg
        );
    }

    #[test]
    fn panic_payloads_of_every_kind_have_a_text() {
        assert_eq!(panic_text(&"a literal"), "a literal");
        assert_eq!(panic_text(&String::from("formatted 3")), "formatted 3");
        assert!(panic_text(&7u8).contains("without a text"));
    }
}
