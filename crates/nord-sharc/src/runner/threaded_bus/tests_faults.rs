//! Failure, stop, limit, telemetry and real-core paths of the threaded bus (the equivalence tests
//! are in `tests.rs`).
use super::synth::{graph, reference, Fault};
use super::tests::{assert_same, bits, cfg, threaded, within};
use super::*;
use crate::core::support::core_with;
use crate::runner::audio_bus::{AudioBus, Dest, Route};
use crate::runner::audio_bus_node::{write_frames, CoreNode, OutTap};
use crate::runner::audio_bus_sy::SyNode;
use crate::runner::fx_run::{FxDrive, FX2};
use crate::runner::pass::PassConfig;
use crate::runner::pass_sched::{Engine, PassJob};
use std::time::Duration;

#[test]
fn a_node_error_is_the_single_thread_error_and_the_host_is_the_prefix_before_it() {
    // node 5 fails at its 3rd pass (tick 6), node 0 at its 9th pass (tick 9): tick 6 comes first
    let faults = [(5, Fault::Error(3)), (0, Fault::Error(9))];
    let mut s = reference(&faults);
    let want = s.run(100).unwrap_err();
    assert!(want.starts_with("tick 6 node 5: boom at pass 3"), "{want}");
    for threads in [1, 2, 7] {
        for seed in 0..5 {
            let (e, left, right) = within(60, move || {
                let mut t = threaded(seed, 80, &faults, cfg(Placement::Threads(threads), 4));
                let e = t.run(100).unwrap_err();
                (e, bits(&t.host.left), bits(&t.host.right))
            });
            assert_eq!(e, want, "{threads} threads, seed {seed}");
            assert_eq!(left, bits(&s.host.left), "host left before the failure");
            assert_eq!(right, bits(&s.host.right));
        }
    }
}

#[test]
fn a_node_panic_is_an_error_that_names_the_node_and_never_hangs() {
    // SMP (node 3) runs every 2nd tick: its pass 10 is tick 20
    let faults = [(3, Fault::Panic(10))];
    for threads in [1, 3, 7] {
        let e = within(60, move || {
            let mut t = threaded(5, 30, &faults, cfg(Placement::Threads(threads), 4));
            let e = t.run(500).unwrap_err();
            let again = t.run(1).unwrap_err();
            assert!(again.contains("failed earlier"), "{again}");
            e
        });
        assert!(
            e.contains("tick 20 node 3: panicked: kaboom at pass 10"),
            "{threads} threads: {e}"
        );
    }
}

#[test]
fn a_panic_in_the_first_and_in_the_last_tick_ends_the_run_too() {
    for (fault, tick) in [(Fault::Panic(0), 0), (Fault::Panic(39), 39)] {
        let faults = [(0, fault)];
        let e = within(60, move || {
            let mut t = threaded(2, 20, &faults, cfg(Placement::PerNode, 3));
            t.run(40).unwrap_err()
        });
        assert!(
            e.starts_with(&format!("tick {tick} node 0: panicked")),
            "{e}"
        );
    }
}

#[test]
fn a_stop_request_ends_the_run_at_a_consistent_tick_boundary() {
    let (t, ran) = within(120, || {
        let mut t = threaded(4, 15, &[], cfg(Placement::Threads(4), 4));
        let stop = t.stop_handle();
        let stopper = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(60));
            stop.stop();
        });
        let tel = t.run(5_000_000).unwrap();
        stopper.join().unwrap();
        (t, tel.ticks)
    });
    assert!(ran > 0 && ran < 5_000_000, "stopped after {ran} ticks");
    assert_eq!(t.tick, ran);
    let mut s = reference(&[]);
    s.run(ran as u32).unwrap();
    assert_same(&t, &s, "after the stop");
    // a stop set before the run runs nothing; cleared, the bus goes on from where it stopped
    let mut t = t;
    let h = t.stop_handle();
    assert!(h.is_set());
    assert_eq!(t.run(10).unwrap().ticks, 0);
    h.clear();
    t.run(25).unwrap();
    s.run(25).unwrap();
    assert_same(&t, &s, "resumed");
}

#[test]
fn an_input_fifo_or_a_slot_that_is_too_small_is_a_named_error() {
    let small_fifo = Config {
        fifo_frames: 2,
        ..Config::default()
    };
    let e = within(30, move || {
        threaded(0, 0, &[], small_fifo).run(50).unwrap_err()
    });
    assert!(
        e.contains("FIFO of node") && e.contains("fifo_frames"),
        "{e}"
    );
    let small_slot = Config {
        slot_frames: 3,
        ..Config::default()
    };
    let e = within(30, move || {
        threaded(0, 0, &[], small_slot).run(50).unwrap_err()
    });
    assert!(e.contains("slot_frames"), "{e}");
}

#[test]
fn construction_rejects_bad_routes_and_placements_and_an_empty_bus_runs() {
    let (nodes, _) = graph(0, 0, &[]);
    let bad = |from, to| Route {
        from,
        to,
        gain: 1.0,
    };
    let e = |r| {
        ThreadedBus::new(graph(0, 0, &[]).0, vec![r], Config::default())
            .err()
            .unwrap()
    };
    assert!(e(bad(9, Dest::Host)).contains("node 9 does not exist"));
    assert!(e(bad(0, Dest::Node(9))).contains("node 9 does not exist"));
    let c = cfg(Placement::Groups(vec![vec![0]]), 2);
    assert!(ThreadedBus::new(nodes, vec![], c)
        .err()
        .unwrap()
        .contains("without a thread"));
    let mut empty = ThreadedBus::new(vec![], vec![], Config::default()).unwrap();
    let tel = within(10, move || empty.run(5).unwrap());
    assert_eq!((tel.ticks, tel.threads.len()), (5, 0));
    let mut zero = threaded(0, 0, &[], Config::default());
    assert_eq!(zero.run(0).unwrap(), RunTelemetry::default());
}

#[test]
fn telemetry_counts_passes_and_time_and_never_enters_the_digest() {
    let mut a = threaded(1, 30, &[], cfg(Placement::Threads(3), 4));
    let ta = within(60, move || {
        let tel = a.run(400).unwrap();
        (tel, a.digest())
    });
    let mut b = threaded(2, 0, &[], cfg(Placement::Threads(3), 4));
    let tb = b.run(400).unwrap();
    assert_eq!(ta.1, b.digest(), "different timing, same digest");
    let (tel, _) = ta;
    assert_eq!((tel.ticks, tel.threads.len()), (400, 3));
    // passes per node over 400 ticks: 0,1,2,6 every tick, 3,4,5 every 2nd
    let passes: u64 = tel.threads.iter().map(|t| t.passes).sum();
    assert_eq!(passes, 4 * 400 + 3 * 200);
    assert!(tel.threads.iter().all(|t| t.ticks == 400 && t.busy_ns > 0));
    assert_eq!(
        tel.threads.iter().flat_map(|t| t.nodes.clone()).count(),
        7,
        "every node on exactly one thread"
    );
    assert!(tel.wall_ns > 0 && tel.busy_ns() <= tel.wall_ns * 3);
    assert!(tel.ideal_speedup() >= 1.0 && tel.speedup_vs(tel.wall_ns) > 0.99);
    assert_eq!(tb.threads.len(), 3);
}

/// A source/sink pair of real cores, as in `audio_bus_node` tests: pass = clear the mailbox,
/// sink delay line in the SDRAM window.
fn core_job(name: &str, trigger: u32) -> PassJob {
    let mut core = core_with(&[0x9004, 0x0000, 0x06be, 0x0012, 0x0000]);
    core.i[0] = trigger;
    PassJob {
        name: name.into(),
        core,
        cfg: PassConfig {
            trigger,
            idle_pc: 0x12_0002,
            max_steps: 100,
            irq: None,
        },
        msgs: Vec::new(),
        msg_base: 0,
        ping_pong: None,
        fx: None,
        isr: None,
        engine: Engine::Interp,
    }
}

fn core_nodes() -> Vec<Box<dyn BusNode + Send>> {
    let mut src = core_job("src", 0xB_00E2);
    write_frames(&mut src.core, 0xB_0300, &[[0.25, -0.25], [0.5, -0.5]]);
    let block = |base| OutTap::Block {
        base,
        frames: 2,
        sign: 1.0,
    };
    let source = CoreNode::new(src, None, block(0xB_0300), 1);
    let mut snk = core_job("fx", 0x0802_0000);
    snk.fx = Some(FxDrive::new(FX2));
    let sink = CoreNode::new(snk, Some((0xB_0400, 2)), block(0xB_0400), 1);
    vec![Box::new(source), Box::new(sink)]
}

#[test]
fn real_core_nodes_run_threaded_like_on_the_single_thread_bus() {
    fn is_send<T: Send>() {}
    is_send::<CoreNode>();
    is_send::<SyNode>();
    let routes = || {
        vec![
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
        ]
    };
    within(60, move || {
        let mut s = AudioBus::new(
            core_nodes()
                .into_iter()
                .map(|n| n as Box<dyn BusNode>)
                .collect(),
            routes(),
        )
        .unwrap();
        assert!(s.post(1, 0x100, 7));
        s.run(40).unwrap();
        let mut t = ThreadedBus::new(core_nodes(), routes(), Config::default()).unwrap();
        assert!(t.post(1, 0x100, 7));
        t.run(40).unwrap();
        assert_same(&t, &s, "two real cores");
        let c = t.node_mut(1).unwrap().core_mut().unwrap();
        assert_eq!(c.dm_read(0x100), Ok(7), "the message was delivered");
        let c = s.nodes_mut()[1].core_mut().unwrap();
        assert_eq!(c.dm_read(0x100), Ok(7));
    });
}

#[test]
fn a_core_that_loses_its_poll_loop_ends_the_threaded_run_with_the_same_error() {
    let make = || {
        let mut j = core_job("stuck", 0xB_00E2);
        j.cfg.idle_pc = 0x12_0100;
        CoreNode::new(
            j,
            None,
            OutTap::Block {
                base: 0xB_0300,
                frames: 1,
                sign: 1.0,
            },
            1,
        )
    };
    let want = AudioBus::new(vec![Box::new(make())], vec![])
        .unwrap()
        .run_tick()
        .unwrap_err();
    let mut t = ThreadedBus::new(vec![Box::new(make())], vec![], Config::default()).unwrap();
    assert_eq!(within(30, move || t.run(3).unwrap_err()), want);
}
