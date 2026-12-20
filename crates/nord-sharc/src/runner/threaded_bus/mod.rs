//! The audio bus of [`super::audio_bus`] run across host threads, bit-identical to the single-thread
//! [`AudioBus::run_tick`](super::audio_bus::AudioBus::run_tick) (bean `ns4-lle1`, design note
//! `docs/research/threaded-bus.md`, spec `docs/specs/lle-engine.md` "Threaded audio bus").
//!
//! Each worker thread owns one or more nodes ([`Placement`]). Frames travel over one pre-allocated
//! SPSC ring per route ([`ring`]); the protocol of [`worker`] (gate, producer epochs, ring room,
//! `done` epoch) replaces the sequential node loop, and the host buffer is summed by the calling
//! thread in tick order. Nothing in a tick locks or allocates in this module (the `Vec<Frame>` a
//! node returns from [`BusNode::run_pass`] is the node's own allocation). Failures and panics of a
//! node come back as an `Err` naming the lowest failing `(tick, node)`, which is what the single
//! thread bus reports too; a stop request ends the run at a tick boundary with every node, ring and
//! host sample consistent ([`StopHandle`]).
//!
//! Limits: nodes must be `Send`; `in_frames()` and `every()` are read once at construction;
//! messages are posted between runs ([`ThreadedBus::post`]); after a node failure the bus refuses
//! further runs. A live (real-time) driver needs persistent threads and a host ring instead of a
//! growing `Vec` (follow-up in the design note).
mod config;
mod digest;
mod exchange;
mod fifo;
mod plan;
mod ring;
mod run;
mod sync;
#[cfg(test)]
mod synth;
mod telemetry;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_between_runs;
#[cfg(test)]
mod tests_faults;
#[cfg(test)]
mod tests_mutants;
mod worker;

pub use config::{Config, Placement};
pub use digest::digest;
pub use telemetry::{RunTelemetry, ThreadStats};

use super::audio_bus::{BusNode, Frame, NodeLevels, PortRoute, Route, Stereo};
use plan::{NodeSlot, Plan, Wiring};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;

/// Asks a running [`ThreadedBus::run`] to stop at the next tick boundary it can reach consistently.
#[derive(Clone, Debug, Default)]
pub struct StopHandle(Arc<AtomicBool>);

impl StopHandle {
    /// Requests the stop. Safe from any thread; a run already stopped ignores it.
    pub fn stop(&self) {
        self.0.store(true, Ordering::Release);
    }

    /// Clears the request so the next run goes on.
    pub fn clear(&self) {
        self.0.store(false, Ordering::Release);
    }

    /// Whether a stop is requested.
    pub fn is_set(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// Nodes, routes and the host buffer of a multi-thread bus.
pub struct ThreadedBus {
    slots: Vec<NodeSlot>,
    plan: Plan,
    /// Worker group of every node (`groups[w]` lists node indices).
    groups: Vec<Vec<usize>>,
    /// Edges that end in the host buffer, in route order.
    host_edges: Vec<usize>,
    cfg: Config,
    stop: StopHandle,
    poisoned: Option<String>,
    /// The system output so far.
    pub host: Stereo,
    /// Ticks run so far.
    pub tick: u64,
}

impl ThreadedBus {
    /// A bus over `nodes` (indexed in order) and `routes`; a route that names a missing node and a
    /// placement that does not cover every node once are errors.
    pub fn new(
        nodes: Vec<Box<dyn BusNode + Send>>,
        routes: Vec<Route>,
        cfg: Config,
    ) -> Result<Self, String> {
        Self::new_with_port_routes(nodes, routes, &[], cfg)
    }

    /// Like [`Self::new`], with additional auxiliary [`PortRoute`]s (reading `from_port` via
    /// [`BusNode::port_output`]).
    pub fn new_with_port_routes(
        nodes: Vec<Box<dyn BusNode + Send>>,
        routes: Vec<Route>,
        port_routes: &[PortRoute],
        cfg: Config,
    ) -> Result<Self, String> {
        let Wiring {
            slots,
            plan,
            groups,
            host_edges,
        } = plan::build_with_port_routes(nodes, &routes, port_routes, &cfg)?;
        Ok(Self {
            slots,
            plan,
            groups,
            host_edges,
            cfg,
            stop: StopHandle::default(),
            poisoned: None,
            host: Stereo::default(),
            tick: 0,
        })
    }

    /// A handle that stops a running [`run`](Self::run) from another thread.
    pub fn stop_handle(&self) -> StopHandle {
        self.stop.clone()
    }

    /// Worker threads a run uses.
    pub fn threads(&self) -> usize {
        self.groups.len()
    }

    /// Frames waiting in the input FIFO of node `n`: what `AudioBus::queued` reports after the same
    /// ticks (a run ends by routing its last tick into the FIFOs).
    pub fn queued(&self, n: usize) -> usize {
        self.slots[n].fifo.len()
    }

    /// The `every()` of node `n` (1 for a missing node).
    pub fn every(&self, n: usize) -> u32 {
        self.plan.every.get(n).map_or(1, |e| *e as u32)
    }

    /// Hands an ARM message to node `n` between runs (see [`BusNode::post`]); `false` when it takes
    /// none.
    pub fn post(&mut self, n: usize, word1: u32, word2: u32) -> bool {
        self.slots
            .get_mut(n)
            .is_some_and(|s| s.node.post(word1, word2))
    }

    /// Puts `frames` at the end of node `n`'s FIFO (start-up fill, host input); `false` when they
    /// do not fit.
    pub fn push_input(&mut self, n: usize, frames: &[Frame]) -> bool {
        self.slots[n].fifo.push_slice(frames)
    }

    /// Frames each node was short of at its passes (zero padded).
    pub fn underruns(&self) -> Vec<u64> {
        self.slots.iter().map(|s| s.underruns).collect()
    }

    /// Input and output levels of each node.
    pub fn node_levels(&self) -> Vec<NodeLevels> {
        self.slots.iter().map(|s| s.levels).collect()
    }

    /// Host time in each node's passes, nanoseconds (a measurement, not part of the output).
    pub fn node_ns(&self) -> Vec<u64> {
        self.slots.iter().map(|s| s.ns).collect()
    }

    /// The node `n`, for inspection between runs.
    pub fn node_mut(&mut self, n: usize) -> Option<&mut dyn BusNode> {
        self.slots
            .get_mut(n)
            .map(|s| &mut *s.node as &mut dyn BusNode)
    }

    /// The digest of the run so far ([`digest`]); equal to the digest of the single-thread bus over
    /// the same graph and ticks.
    pub fn digest(&self) -> u64 {
        digest(&self.host, &self.underruns(), &self.node_levels())
    }
}

#[cfg(test)]
mod unit {
    use super::*;

    #[test]
    fn stop_handles_share_one_flag_and_a_new_bus_reports_its_shape() {
        let bus = ThreadedBus::new(vec![], vec![], Config::default()).unwrap();
        let (a, b) = (bus.stop_handle(), bus.stop_handle());
        assert!(!a.is_set());
        b.stop();
        assert!(a.is_set(), "clones share the flag");
        a.clear();
        assert!(!b.is_set());
        assert_eq!((bus.threads(), bus.tick, bus.every(0)), (0, 0, 1));
        assert!(bus.host.left.is_empty() && bus.underruns().is_empty());
    }
}
