//! The wiring of a [`ThreadedBus`](super::ThreadedBus), built once at construction: the ring of
//! every route, the per-node state, which worker owns which node and which workers wait for which.
use super::config::Config;
use super::fifo::FrameFifo;
use super::ring::FrameRing;
use crate::runner::audio_bus::{BusNode, Dest, Frame, NodeLevels, PortRoute, Route};
use std::collections::BTreeMap;

/// One route of the bus with its ring.
pub struct Edge {
    pub from: usize,
    /// Auxiliary output port read on `from` (`None` reads the node's main pass output).
    pub from_port: Option<u32>,
    pub to: Dest,
    pub gain: f32,
    pub ring: FrameRing,
}

/// The immutable wiring shared by all threads.
pub struct Plan {
    pub edges: Vec<Edge>,
    /// `every()` of each node, at least 1 (read once at construction).
    pub every: Vec<u64>,
    /// For each worker, the other workers it consumes from.
    pub deps: Vec<Vec<usize>>,
    /// A deliberate bug a test switches on to prove the tests would notice it.
    #[cfg(test)]
    pub mutation: Mutation,
}

/// Deliberate bugs of the exchange, for the tests that prove the equivalence tests are not blind
/// (`tests_mutants.rs`). Test builds only.
#[cfg(test)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mutation {
    None,
    /// Sum the inbound routes of a node in reverse route order.
    ReverseRoutes,
    /// Let a consumer start tick `t` when its producers have only completed tick `t - 2`.
    ShortProducerWait,
}

impl Plan {
    /// How many ticks short of `t` a producer's `done` may be when a consumer starts tick `t`:
    /// always 0 (the barrier B2), except under [`Mutation::ShortProducerWait`] in tests.
    pub fn b2_slack(&self) -> u64 {
        #[cfg(test)]
        if self.mutation == Mutation::ShortProducerWait {
            return 1;
        }
        0
    }
}

/// One node with the state the bus keeps for it between ticks.
pub struct NodeSlot {
    pub index: usize,
    pub node: Box<dyn BusNode + Send>,
    pub in_frames: usize,
    pub fifo: FrameFifo,
    /// Scratch: the summed inbound entries of one tick (capacity `slot_frames`).
    pub acc: Vec<Frame>,
    /// Scratch: the input of one pass (capacity `in_frames`).
    pub input: Vec<Frame>,
    /// Port FIFOs and per-pass input buffers for separately routed node inputs.
    pub port_fifos: BTreeMap<u32, FrameFifo>,
    pub port_inputs: Vec<(u32, Vec<Frame>)>,
    /// Inbound routes into this node, in route order (indices into `Plan::edges`).
    pub inputs: Vec<usize>,
    /// Outbound routes of this node, in route order.
    pub outputs: Vec<usize>,
    /// Outbound auxiliary port routes of this node, in route order.
    pub port_outputs: Vec<usize>,
    pub underruns: u64,
    pub levels: NodeLevels,
    /// Host time spent in this node's passes, nanoseconds (a measurement).
    pub ns: u64,
}

/// Everything `ThreadedBus::new` derives from nodes, routes and the configuration.
pub struct Wiring {
    pub slots: Vec<NodeSlot>,
    pub plan: Plan,
    /// Node indices of each worker thread.
    pub groups: Vec<Vec<usize>>,
    /// Routes that end in the host buffer, in route order.
    pub host_edges: Vec<usize>,
}

/// Checks the routes (the messages of the single-thread bus) and builds the wiring.
#[cfg(test)]
pub fn build(
    nodes: Vec<Box<dyn BusNode + Send>>,
    routes: &[Route],
    cfg: &Config,
) -> Result<Wiring, String> {
    build_with_port_routes(nodes, routes, &[], cfg)
}

/// Checks `routes` and auxiliary `port_routes` and builds the wiring.
pub fn build_with_port_routes(
    nodes: Vec<Box<dyn BusNode + Send>>,
    routes: &[Route],
    port_routes: &[PortRoute],
    cfg: &Config,
) -> Result<Wiring, String> {
    let n = nodes.len();
    for r in routes {
        let bad = |i: usize| format!("route {r:?}: node {i} does not exist ({n} nodes)");
        if r.from >= n {
            return Err(bad(r.from));
        }
        if let Some(t) = r.to.node() {
            if t >= n {
                return Err(bad(t));
            }
        }
    }
    for r in port_routes {
        let bad = |i: usize| format!("port route {r:?}: node {i} does not exist ({n} nodes)");
        if r.from >= n {
            return Err(bad(r.from));
        }
        if let Some(t) = r.to.node() {
            if t >= n {
                return Err(bad(t));
            }
        }
    }
    let groups = cfg.placement.groups(n)?;
    let mut owner = vec![0usize; n];
    for (w, g) in groups.iter().enumerate() {
        for &i in g {
            owner[i] = w;
        }
    }
    let every: Vec<u64> = nodes.iter().map(|x| u64::from(x.every().max(1))).collect();
    let ring_slots = cfg.depth.max(1) + 1;
    let edges: Vec<Edge> = routes
        .iter()
        .map(|r| Edge {
            from: r.from,
            from_port: None,
            to: r.to,
            gain: r.gain,
            ring: FrameRing::new(ring_slots, cfg.slot_frames),
        })
        .chain(port_routes.iter().map(|r| Edge {
            from: r.from,
            from_port: Some(r.from_port),
            to: r.to,
            gain: r.gain,
            ring: FrameRing::new(ring_slots, cfg.slot_frames),
        }))
        .collect();
    let mut deps = vec![Vec::new(); groups.len()];
    for e in &edges {
        if let Some(t) = e.to.node() {
            let (p, c) = (owner[e.from], owner[t]);
            if p != c && !deps[c].contains(&p) {
                deps[c].push(p);
            }
        }
    }
    deps.iter_mut().for_each(|d| d.sort_unstable());
    let slots = nodes
        .into_iter()
        .enumerate()
        .map(|(i, node)| {
            let port_fifos: BTreeMap<_, _> = edges
                .iter()
                .filter_map(|edge| match edge.to {
                    Dest::NodePort { node, port } if node == i => Some((port, ())),
                    _ => None,
                })
                .map(|(port, ())| (port, FrameFifo::new(cfg.fifo_frames)))
                .collect();
            let port_inputs = port_fifos
                .keys()
                .map(|&port| (port, Vec::with_capacity(node.in_frames())))
                .collect();
            NodeSlot {
                index: i,
                in_frames: node.in_frames(),
                fifo: FrameFifo::new(cfg.fifo_frames),
                acc: Vec::with_capacity(cfg.slot_frames),
                input: Vec::with_capacity(node.in_frames()),
                port_fifos,
                port_inputs,
                inputs: (0..edges.len())
                    .filter(|&e| edges[e].to.node() == Some(i))
                    .collect(),
                outputs: (0..edges.len())
                    .filter(|&e| edges[e].from == i && edges[e].from_port.is_none())
                    .collect(),
                port_outputs: (0..edges.len())
                    .filter(|&e| edges[e].from == i && edges[e].from_port.is_some())
                    .collect(),
                underruns: 0,
                levels: NodeLevels::default(),
                ns: 0,
                node,
            }
        })
        .collect();
    let host_edges = (0..edges.len())
        .filter(|&e| edges[e].to == Dest::Host)
        .collect();
    Ok(Wiring {
        slots,
        plan: Plan {
            edges,
            every,
            deps,
            #[cfg(test)]
            mutation: Mutation::None,
        },
        groups,
        host_edges,
    })
}

/// Two-node fixture shared by the worker and exchange tests.
#[cfg(test)]
pub(super) mod fixtures {
    use super::*;
    use crate::runner::audio_bus::tests::{Counter, Doubler};

    /// A plan of two nodes (counter 0 -> doubler 1 -> host) on one worker, and their slots.
    pub fn two_node_plan(every1: u32) -> (Plan, Vec<NodeSlot>) {
        let edges = vec![
            Edge {
                from: 0,
                from_port: None,
                to: Dest::Node(1),
                gain: 1.0,
                ring: FrameRing::new(3, 4),
            },
            Edge {
                from: 1,
                from_port: None,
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
            port_fifos: BTreeMap::new(),
            port_inputs: Vec::new(),
            inputs,
            outputs,
            port_outputs: Vec::new(),
            underruns: 0,
            levels: NodeLevels::default(),
            ns: 0,
        };
        let counter = Counter {
            n: 0.0,
            frames: 2,
            every: 1,
        };
        let doubler = Doubler {
            frames: 2,
            every: every1,
        };
        let slots = vec![
            mk(0, Box::new(counter), vec![], vec![0]),
            mk(1, Box::new(doubler), vec![0], vec![1]),
        ];
        let plan = Plan {
            edges,
            every: vec![1, u64::from(every1)],
            deps: vec![vec![]],
            mutation: Mutation::None,
        };
        (plan, slots)
    }

    #[test]
    fn the_fixture_is_a_counter_into_a_doubler_into_the_host() {
        let (plan, slots) = two_node_plan(2);
        assert_eq!((plan.edges.len(), slots.len()), (2, 2));
        assert_eq!(plan.every, vec![1, 2]);
        assert_eq!(plan.b2_slack(), 0);
    }
}

#[cfg(test)]
mod tests {
    use super::super::config::Placement;
    use super::*;
    use crate::runner::audio_bus::tests::{Counter, Doubler};

    fn route(from: usize, to: Dest) -> Route {
        Route {
            from,
            to,
            gain: 1.0,
        }
    }

    fn nodes() -> Vec<Box<dyn BusNode + Send>> {
        vec![
            Box::new(Counter {
                n: 0.0,
                frames: 2,
                every: 1,
            }),
            Box::new(Counter {
                n: 0.0,
                frames: 2,
                every: 1,
            }),
            Box::new(Doubler {
                frames: 4,
                every: 2,
            }),
        ]
    }

    #[test]
    fn routes_become_rings_and_per_node_lists_in_route_order_and_cross_thread_deps() {
        let routes = [
            route(1, Dest::Node(2)),
            route(0, Dest::Node(2)),
            route(2, Dest::Host),
            route(0, Dest::Host),
        ];
        let w = build(nodes(), &routes, &Config::default()).unwrap();
        assert_eq!(w.groups, vec![vec![0], vec![1], vec![2]]);
        assert_eq!(w.slots[2].inputs, vec![0, 1], "route order, not node order");
        assert_eq!(
            (w.slots[0].outputs.clone(), w.slots[2].outputs.clone()),
            (vec![1, 3], vec![2])
        );
        assert_eq!(w.host_edges, vec![2, 3]);
        assert_eq!(w.plan.every, vec![1, 1, 2]);
        assert_eq!(w.plan.deps, vec![vec![], vec![], vec![0, 1]]);
        assert_eq!(w.slots[2].in_frames, 4);
        assert!(w.plan.edges.iter().all(|e| e.ring.slot_frames() == 16));
    }

    #[test]
    fn nodes_on_one_thread_do_not_depend_on_their_own_worker() {
        let cfg = Config {
            placement: Placement::Groups(vec![vec![0, 2], vec![1]]),
            ..Config::default()
        };
        let routes = [route(0, Dest::Node(2)), route(1, Dest::Node(2))];
        let w = build(nodes(), &routes, &cfg).unwrap();
        assert_eq!(w.plan.deps, vec![vec![1], vec![]]);
    }

    #[test]
    fn a_route_to_a_missing_node_is_refused() {
        let e = |r| build(nodes(), &[r], &Config::default()).err().unwrap();
        assert!(e(route(9, Dest::Host)).contains("node 9 does not exist (3 nodes)"));
        assert!(e(route(0, Dest::Node(3))).contains("node 3 does not exist"));
    }
}
