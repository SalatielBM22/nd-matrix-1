//! The data steps of a worker tick: routing the entries of the previous tick into the node FIFOs
//! and running the passes (see [`super::worker`] for the order and the barrier points).
use super::plan::{NodeSlot, Plan};
use super::ring::{PopErr, Push};
use super::sync::{Shared, Wait};
use super::telemetry::{ThreadStats, WaitStats};
use std::any::Any;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::time::Instant;

/// How a step ended without finishing.
pub(super) enum Stop {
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
pub(super) fn route_in(plan: &Plan, slot: &mut NodeSlot, tick: u64) -> Result<(), Stop> {
    slot.acc.clear();
    for (_, frames) in &mut slot.port_inputs {
        frames.clear();
    }
    for k in 0..slot.inputs.len() {
        let e = input_edge(plan, slot, k);
        let edge = &plan.edges[e];
        if !tick.is_multiple_of(plan.every[edge.from]) {
            continue;
        }
        let target = match edge.to {
            crate::runner::audio_bus::Dest::Node(_) => &mut slot.acc,
            crate::runner::audio_bus::Dest::NodePort { port, .. } => slot
                .port_inputs
                .iter_mut()
                .find(|(id, _)| *id == port)
                .map(|(_, frames)| frames)
                .expect("port input was built from the route list"),
            crate::runner::audio_bus::Dest::Host => unreachable!("host route is not a node input"),
        };
        edge.ring.pop_add(tick, target).map_err(|err| {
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
    for (port, frames) in &slot.port_inputs {
        if !slot
            .port_fifos
            .get_mut(port)
            .expect("port FIFO was built from the route list")
            .push_slice(frames)
        {
            return Err(Stop::Fail(
                slot.index,
                format!("input FIFO of node {} port {port} overflows", slot.index),
            ));
        }
    }
    Ok(())
}

/// Step 4 for one due node: input, pass, levels, pushes.
pub(super) fn run_pass(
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
    for (port, frames) in &mut slot.port_inputs {
        frames.clear();
        let fifo = slot
            .port_fifos
            .get_mut(port)
            .expect("port FIFO was built from the route list");
        while frames.len() < slot.in_frames {
            match fifo.pop() {
                Some(f) => frames.push(f),
                None => {
                    frames.push([0.0; 2]);
                    slot.underruns += 1;
                }
            }
        }
    }
    let ports: Vec<_> = slot
        .port_inputs
        .iter()
        .map(|(port, frames)| (*port, frames.as_slice()))
        .collect();
    let ran = catch_unwind(AssertUnwindSafe(|| {
        slot.node.run_pass_with_ports(&slot.input, &ports)
    }));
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
    for (_, frames) in &slot.port_inputs {
        slot.levels.input.add(frames, tick);
    }
    slot.levels.output.add(&out, tick);
    let ns = t0.elapsed().as_nanos() as u64;
    slot.ns += ns;
    stats.busy_ns += ns;
    stats.passes += 1;
    for &e in &slot.outputs {
        push_edge(&plan.edges[e], slot.index, tick, &out, shared, waits)?;
    }
    for &e in &slot.port_outputs {
        let edge = &plan.edges[e];
        let port = edge
            .from_port
            .expect("port_outputs only holds auxiliary port edges");
        let pout = slot.node.port_output(port);
        push_edge(edge, slot.index, tick, pout, shared, waits)?;
    }
    Ok(())
}

fn push_edge(
    edge: &super::plan::Edge,
    node: usize,
    tick: u64,
    frames: &[crate::runner::audio_bus::Frame],
    shared: &Shared,
    waits: &mut WaitStats,
) -> Result<(), Stop> {
    loop {
        match edge.ring.try_push(tick, frames, edge.gain) {
            Push::Done => return Ok(()),
            Push::TooLong => {
                return Err(Stop::Fail(
                    node,
                    format!(
                        "tick {tick} node {node}: pass produced {} frames, a ring slot holds {} (Config::slot_frames)",
                        frames.len(),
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

/// The `k`-th inbound route of `slot`, in route order. Under `cfg(test)` a plan can reverse that
/// order (`Mutation::ReverseRoutes`) so a test can prove the sums really depend on it.
fn input_edge(plan: &Plan, slot: &NodeSlot, k: usize) -> usize {
    #[cfg(test)]
    if plan.mutation == super::plan::Mutation::ReverseRoutes {
        return slot.inputs[slot.inputs.len() - 1 - k];
    }
    let _ = plan;
    slot.inputs[k]
}

/// Routes the entries of `tick` into `slot`'s FIFO from the calling thread, for the end of a run
/// (all workers joined): the single-thread bus does this at the end of every tick, so the FIFOs
/// of a [`ThreadedBus`](super::ThreadedBus) must hold the same frames whenever no run is active.
pub(super) fn drain_tick(plan: &Plan, slot: &mut NodeSlot, tick: u64) -> Result<(), String> {
    match route_in(plan, slot, tick) {
        Ok(()) => Ok(()),
        Err(Stop::Fail(_, msg)) => Err(msg),
        Err(Stop::Bail) => Err("internal: drain of a finished run was interrupted".to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::super::fifo::FrameFifo;
    use super::super::plan::fixtures::two_node_plan;
    use super::super::sync::Shared;
    use super::*;
    use crate::runner::audio_bus::tests::Counter;
    use crate::runner::audio_bus::{BusNode, Frame};

    fn fail_msg(r: Result<(), Stop>) -> String {
        match r {
            Err(Stop::Fail(_, m)) => m,
            Err(Stop::Bail) => "bail".into(),
            Ok(()) => "ok".into(),
        }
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
        let shared = Shared::new(1, 0, 5, 8);
        let (mut stats, mut waits) = Default::default();
        let (plan, mut slots) = two_node_plan(1);
        slots[0].node = Box::new(Boom);
        let m = fail_msg(run_pass(
            &plan,
            &shared,
            &mut slots[0],
            0,
            &mut stats,
            &mut waits,
        ));
        assert!(m.contains("tick 0 node 0: panicked: kaboom"), "{m}");

        let (plan, mut slots) = two_node_plan(1);
        slots[0].node = Box::new(Counter {
            n: 0.0,
            frames: 9,
            every: 1,
        });
        let m = fail_msg(run_pass(
            &plan,
            &shared,
            &mut slots[0],
            0,
            &mut stats,
            &mut waits,
        ));
        assert!(m.contains("slot_frames"), "{m}");
    }

    #[test]
    fn a_pass_waiting_for_ring_room_leaves_when_the_run_is_aborted() {
        let (plan, mut slots) = two_node_plan(1);
        // fill the outbound ring (3 slots) so the next push must wait
        for t in 0..3 {
            plan.edges[0].ring.try_push(t, &[[1.0, 1.0]], 1.0);
        }
        let shared = Shared::new(1, 0, 9, 8);
        shared
            .abort
            .store(true, std::sync::atomic::Ordering::Release);
        let (mut stats, mut waits) = Default::default();
        let r = run_pass(&plan, &shared, &mut slots[0], 3, &mut stats, &mut waits);
        assert!(matches!(r, Err(Stop::Bail)), "{}", fail_msg(r));
        assert_eq!(waits.stalls, 1, "it did wait first");
    }

    #[test]
    fn a_fifo_that_cannot_take_the_arriving_frames_is_a_named_failure() {
        let (plan, mut slots) = two_node_plan(1);
        slots[1].fifo = FrameFifo::new(1);
        plan.edges[0]
            .ring
            .try_push(0, &[[1.0, 1.0], [2.0, 2.0]], 1.0);
        let m = fail_msg(route_in(&plan, &mut slots[1], 0));
        assert!(m.contains("fifo_frames"), "{m}");
    }

    #[test]
    fn a_wrong_ring_tick_or_a_missing_entry_is_reported_not_summed() {
        let (plan, mut slots) = two_node_plan(1);
        plan.edges[0].ring.try_push(5, &[[1.0, 1.0]], 1.0);
        let m = fail_msg(route_in(&plan, &mut slots[1], 0));
        assert!(m.contains("internal") && m.contains("tick 5"), "{m}");
        let (plan, mut slots) = two_node_plan(1);
        let m = fail_msg(route_in(&plan, &mut slots[1], 0));
        assert!(m.contains("no entry published"), "{m}");
    }

    #[test]
    fn draining_a_tick_moves_its_entries_into_the_fifo_and_reports_errors_as_text() {
        let (plan, mut slots) = two_node_plan(1);
        plan.edges[0]
            .ring
            .try_push(4, &[[1.0, 2.0], [3.0, 4.0]], 0.5);
        drain_tick(&plan, &mut slots[1], 4).unwrap();
        assert_eq!(slots[1].fifo.len(), 2);
        assert_eq!(slots[1].fifo.pop(), Some([0.5, 1.0]));
        assert!(drain_tick(&plan, &mut slots[1], 5)
            .unwrap_err()
            .contains("no entry"));
    }

    #[test]
    fn panic_payloads_of_every_kind_have_a_text() {
        assert_eq!(panic_text(&"a literal"), "a literal");
        assert_eq!(panic_text(&String::from("formatted 3")), "formatted 3");
        assert!(panic_text(&7u8).contains("without a text"));
    }
}
