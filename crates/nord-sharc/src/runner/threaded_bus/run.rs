//! The coordinator of [`ThreadedBus::run`]: spawns the workers, drives the epoch gate, sums the host
//! routes in tick order, handles the stop request and collects failures and telemetry.
use super::exchange::{drain_tick, panic_text};
use super::plan::{NodeSlot, Plan};
use super::sync::{Failure, Shared, Wait};
use super::telemetry::{RunTelemetry, ThreadStats, WaitStats};
use super::worker::run_worker;
use super::ThreadedBus;
use crate::runner::audio_bus::{Frame, Stereo};
use std::sync::atomic::Ordering;
use std::time::Instant;

/// Sums the host entries of `tick` in route order and appends them to the host buffer (the
/// `to_host` of the single-thread tick).
fn consume_host(
    plan: &Plan,
    host_edges: &[usize],
    host: &mut Stereo,
    tick: u64,
    acc: &mut Vec<Frame>,
) -> Result<(), String> {
    acc.clear();
    for &e in host_edges {
        let edge = &plan.edges[e];
        if !tick.is_multiple_of(plan.every[edge.from]) {
            continue;
        }
        edge.ring
            .pop_add(tick, acc)
            .map_err(|err| format!("internal: host route {e} at tick {tick}: {err:?}"))?;
    }
    for f in acc.iter() {
        host.left.push(f[0]);
        host.right.push(f[1]);
    }
    Ok(())
}

impl ThreadedBus {
    /// Runs `ticks` ticks on the worker threads; returns what each thread spent. Ends early (with
    /// `Ok`, `ticks` in the telemetry below the request) when the [`StopHandle`] fires: the bus is
    /// then exactly the single-thread bus after `telemetry.ticks` more ticks.
    pub fn run(&mut self, ticks: u32) -> Result<RunTelemetry, String> {
        if let Some(p) = &self.poisoned {
            return Err(format!("the bus failed earlier and cannot run: {p}"));
        }
        if ticks == 0 || self.stop.is_set() {
            return Ok(RunTelemetry::default());
        }
        let start = self.tick;
        let end = start + u64::from(ticks);
        let t0 = Instant::now();
        let shared = Shared::new(self.groups.len(), start, end, self.cfg.depth.max(1) as u64);
        let mut by_worker: Vec<Vec<&mut NodeSlot>> =
            self.groups.iter().map(|_| Vec::new()).collect();
        let mut owner = vec![0usize; self.slots.len()];
        for (w, g) in self.groups.iter().enumerate() {
            g.iter().for_each(|&i| owner[i] = w);
        }
        for s in self.slots.iter_mut() {
            by_worker[owner[s.index]].push(s);
        }
        let plan = &self.plan;
        let mut acc: Vec<Frame> = Vec::with_capacity(self.cfg.slot_frames);
        let mut coord = WaitStats::default();
        let mut tc = start;
        let mut failures: Vec<Failure> = Vec::new();
        let mut threads: Vec<ThreadStats> = Vec::new();
        let mut host_err: Option<String> = None;
        std::thread::scope(|s| {
            let mut handles = Vec::new();
            for (w, mut group) in by_worker.into_iter().enumerate() {
                let shared = &shared;
                let nodes: Vec<usize> = group.iter().map(|g| g.index).collect();
                let spawned = std::thread::Builder::new()
                    .name(format!("threaded-bus-{w}"))
                    .spawn_scoped(s, move || {
                        let mut stats = ThreadStats {
                            thread: w,
                            nodes,
                            ..ThreadStats::default()
                        };
                        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                            run_worker(plan, shared, w, &mut group, start, &mut stats)
                        }));
                        let failure = match r {
                            Ok(f) => f,
                            Err(p) => {
                                shared.abort.store(true, Ordering::Release);
                                Some(Failure {
                                    tick: shared.done[w].load(Ordering::Acquire),
                                    node: usize::MAX,
                                    msg: format!("worker {w} panicked: {}", panic_text(p.as_ref())),
                                })
                            }
                        };
                        (failure, stats)
                    });
                match spawned {
                    Ok(h) => handles.push(h),
                    Err(e) => {
                        shared.abort.store(true, Ordering::Release);
                        failures.push(Failure {
                            tick: start,
                            node: usize::MAX,
                            msg: format!("cannot spawn worker {w}: {e}"),
                        });
                        break;
                    }
                }
            }
            // the coordinator: epoch gate, early stop and the host buffer, in tick order
            let mut stopped = false;
            while tc < shared.limit.load(Ordering::Acquire) {
                let want_stop = |st: bool| !st && self.stop.is_set();
                let r = shared.wait(tc + 1, false, &mut coord, |s| {
                    s.min_done() > tc || want_stop(stopped)
                });
                if r == Wait::Bail {
                    break;
                }
                if want_stop(stopped) {
                    stopped = true;
                    let g = shared.gate.load(Ordering::Acquire);
                    shared.limit.fetch_min(g, Ordering::AcqRel);
                    continue;
                }
                if shared.min_done() <= tc {
                    continue;
                }
                if let Err(e) = consume_host(plan, &self.host_edges, &mut self.host, tc, &mut acc) {
                    host_err = Some(e);
                    shared.abort.store(true, Ordering::Release);
                    break;
                }
                tc += 1;
                let g =
                    (tc + self.cfg.depth.max(1) as u64).min(shared.limit.load(Ordering::Acquire));
                shared.gate.fetch_max(g, Ordering::AcqRel);
            }
            for h in handles {
                match h.join() {
                    Ok((f, st)) => {
                        failures.extend(f);
                        threads.push(st);
                    }
                    Err(p) => failures.push(Failure {
                        tick: start,
                        node: usize::MAX,
                        msg: format!("a worker thread died: {}", panic_text(p.as_ref())),
                    }),
                }
            }
        });
        threads.sort_by_key(|t| t.thread);
        let min_done = shared.min_done();
        let fail_at = shared.failed_at.load(Ordering::Acquire);
        let reached = shared
            .limit
            .load(Ordering::Acquire)
            .min(min_done)
            .min(fail_at);
        // the workers are joined: every tick below `reached` completed, flush its host entries
        while host_err.is_none() && tc < reached {
            if let Err(e) = consume_host(&self.plan, &self.host_edges, &mut self.host, tc, &mut acc)
            {
                host_err = Some(e);
            }
            tc += 1;
        }
        let failure = failures.into_iter().min_by_key(Failure::key);
        if failure.is_none() && host_err.is_none() && tc > start {
            // the single-thread bus routes the frames of a tick into the FIFOs at the end of that
            // tick: do the same for the last tick of this run, so `queued` and `push_input`
            // between runs see what they see on `AudioBus`
            for slot in self.slots.iter_mut() {
                if let Err(e) = drain_tick(&self.plan, slot, tc - 1) {
                    host_err = Some(e);
                    break;
                }
            }
        }
        self.tick = tc;
        if let Some(f) = failure {
            self.poisoned = Some(f.msg.clone());
            return Err(f.msg);
        }
        if let Some(e) = host_err {
            self.poisoned = Some(e.clone());
            return Err(e);
        }
        Ok(RunTelemetry {
            ticks: tc - start,
            wall_ns: t0.elapsed().as_nanos() as u64,
            coord_wait_ns: coord.ns,
            threads,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::config::Config;
    use super::*;

    #[test]
    fn a_run_of_zero_ticks_and_a_run_after_a_failure_do_nothing_or_say_why() {
        let mut bus = ThreadedBus::new(vec![], vec![], Config::default()).unwrap();
        assert_eq!(bus.run(0).unwrap(), RunTelemetry::default());
        bus.poisoned = Some("node 3 broke".into());
        let e = bus.run(5).unwrap_err();
        assert!(
            e.contains("failed earlier") && e.contains("node 3 broke"),
            "{e}"
        );
        assert_eq!(bus.tick, 0);
    }

    #[test]
    fn threaded_bus_keeps_auxiliary_node_ports_separate_from_main_input() {
        use crate::runner::audio_bus::tests::{Counter, PortAdder};
        use crate::runner::audio_bus::{Dest, Route};
        let nodes: Vec<Box<dyn crate::runner::audio_bus::BusNode + Send>> = vec![
            Box::new(Counter {
                n: 0.0,
                frames: 1,
                every: 1,
            }),
            Box::new(PortAdder { port: 9 }),
        ];
        let routes = vec![
            Route {
                from: 0,
                to: Dest::Node(1),
                gain: 1.0,
            },
            Route {
                from: 0,
                to: Dest::NodePort { node: 1, port: 9 },
                gain: 0.5,
            },
            Route {
                from: 1,
                to: Dest::Host,
                gain: 1.0,
            },
        ];
        let mut bus = ThreadedBus::new(nodes, routes, Config::default()).unwrap();
        bus.run(2).unwrap();
        assert_eq!(bus.host.left, vec![0.0, 1.5]);
        assert_eq!(bus.host.right, vec![0.0, -1.5]);
    }

    #[test]
    fn threaded_bus_routes_auxiliary_output_ports_to_node_ports() {
        use crate::runner::audio_bus::tests::PortAdder;
        use crate::runner::audio_bus::{BusNode, Dest, Frame, PortRoute, Route};
        struct AuxSource {
            aux: Vec<Frame>,
        }
        impl BusNode for AuxSource {
            fn in_frames(&self) -> usize {
                0
            }
            fn run_pass(&mut self, _: &[Frame]) -> Result<Vec<Frame>, String> {
                self.aux = vec![[0.25, -0.5]];
                Ok(vec![[1.0, -1.0]])
            }
            fn port_output(&self, port: u32) -> &[Frame] {
                if port == 2 {
                    &self.aux
                } else {
                    &[]
                }
            }
        }
        let nodes: Vec<Box<dyn BusNode + Send>> = vec![
            Box::new(AuxSource { aux: Vec::new() }),
            Box::new(PortAdder { port: 9 }),
        ];
        let routes = vec![
            Route {
                from: 0,
                to: Dest::Node(1),
                gain: 1.0,
            },
            Route {
                from: 1,
                to: Dest::Host,
                gain: 1.0,
            },
        ];
        let port_routes = [PortRoute {
            from: 0,
            from_port: 2,
            to: Dest::NodePort { node: 1, port: 9 },
            gain: 1.0,
        }];
        let mut bus =
            ThreadedBus::new_with_port_routes(nodes, routes, &port_routes, Config::default())
                .unwrap();
        bus.run(2).unwrap();
        assert_eq!(bus.host.left, vec![0.0, 1.25]);
        assert_eq!(bus.host.right, vec![0.0, -1.5]);
    }

    #[test]
    fn the_host_sum_follows_route_order_and_skips_producers_that_did_not_run() {
        use super::super::config::Config;
        use crate::runner::audio_bus::tests::Counter;
        use crate::runner::audio_bus::{Dest, Route};
        let nodes: Vec<Box<dyn crate::runner::audio_bus::BusNode + Send>> = vec![
            Box::new(Counter {
                n: 0.0,
                frames: 1,
                every: 1,
            }),
            Box::new(Counter {
                n: 10.0,
                frames: 2,
                every: 2,
            }),
        ];
        let routes = vec![
            Route {
                from: 0,
                to: Dest::Host,
                gain: 1.0,
            },
            Route {
                from: 1,
                to: Dest::Host,
                gain: 0.5,
            },
        ];
        let mut bus = ThreadedBus::new(nodes, routes, Config::default()).unwrap();
        bus.run(2).unwrap();
        // tick 0: 1 + 0.5 * 11 and 0.5 * 12 (the second producer is longer); tick 1: 2 only
        assert_eq!(bus.host.left, vec![6.5, 6.0, 2.0]);
    }
}
