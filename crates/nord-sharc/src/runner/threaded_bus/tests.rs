//! Equivalence of the threaded bus with the single-thread [`AudioBus`], under thread timing noise,
//! and its failure, stop and shutdown paths.
use super::synth::{graph, reference, Faults};
use super::*;
use crate::runner::audio_bus::AudioBus;
use std::time::Duration;

/// Runs `f` on a thread and fails the test (instead of hanging CI) when it does not return.
pub(super) fn within<T: Send + 'static>(secs: u64, f: impl FnOnce() -> T + Send + 'static) -> T {
    let (tx, rx) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let _ = tx.send(f());
    });
    match rx.recv_timeout(Duration::from_secs(secs)) {
        Ok(v) => v,
        Err(std::sync::mpsc::RecvTimeoutError::Timeout) => panic!("the run hung ({secs} s)"),
        Err(std::sync::mpsc::RecvTimeoutError::Disconnected) => {
            panic!("the closure panicked before it returned (see the panic message above)")
        }
    }
}

pub(super) fn threaded(seed: u64, max_us: u64, faults: &Faults, cfg: Config) -> ThreadedBus {
    let (nodes, routes) = graph(seed, max_us, faults);
    ThreadedBus::new(nodes, routes, cfg).unwrap()
}

pub(super) fn bits(v: &[f32]) -> Vec<u32> {
    v.iter().map(|x| x.to_bits()).collect()
}

/// Asserts the threaded bus is the single-thread bus: host bits, counters, levels and digest.
pub(super) fn assert_same(t: &ThreadedBus, s: &AudioBus, what: &str) {
    assert_eq!(t.tick, s.tick, "{what}: ticks");
    assert_eq!(bits(&t.host.left), bits(&s.host.left), "{what}: left");
    assert_eq!(bits(&t.host.right), bits(&s.host.right), "{what}: right");
    assert_eq!(t.underruns(), s.underruns, "{what}: underruns");
    assert_eq!(t.node_levels(), s.node_levels, "{what}: levels");
    assert_eq!(
        t.digest(),
        digest(&s.host, &s.underruns, &s.node_levels),
        "{what}: digest"
    );
}

pub(super) fn cfg(placement: Placement, depth: usize) -> Config {
    Config {
        placement,
        depth,
        ..Config::default()
    }
}

#[test]
fn one_to_n_threads_with_timing_jitter_give_the_single_thread_result() {
    let mut s = reference(&[]);
    s.run(1500).unwrap();
    assert!(
        s.underruns.iter().any(|u| *u > 0),
        "start-up underruns are part of the check"
    );
    for threads in [1, 2, 3, 4, 7] {
        let t = within(120, move || {
            let mut t = threaded(threads as u64, 60, &[], cfg(Placement::Threads(threads), 4));
            let tel = t.run(1500).unwrap();
            assert_eq!(tel.threads.len(), threads.min(7));
            t
        });
        assert_same(&t, &s, &format!("{threads} threads"));
    }
    let t = within(120, || {
        let mut t = threaded(99, 60, &[], Config::default());
        t.run(1500).unwrap();
        t
    });
    assert_eq!(t.threads(), 7);
    assert_same(&t, &s, "one thread per node");
}

#[test]
fn the_slack_depth_and_the_run_chunking_do_not_change_the_result() {
    let mut s = reference(&[]);
    s.run(900).unwrap();
    for depth in [1, 2, 16] {
        let t = within(120, move || {
            let mut t = threaded(7, 30, &[], cfg(Placement::PerNode, depth));
            for chunk in [1, 37, 300, 1, 561] {
                t.run(chunk).unwrap();
            }
            t
        });
        assert_same(&t, &s, &format!("depth {depth}, five runs"));
    }
}

#[test]
fn explicit_and_balanced_placements_give_the_same_result() {
    let mut s = reference(&[]);
    s.run(600).unwrap();
    let placements = [
        Placement::Groups(vec![vec![4, 5, 6], vec![0, 1, 2, 3]]),
        Placement::Groups(vec![vec![6], vec![5], vec![4, 3], vec![0, 1, 2]]),
        Placement::balanced(&[10, 10, 10, 5, 20, 20, 10], 3),
    ];
    for p in placements {
        let t = within(120, move || {
            let mut t = threaded(3, 40, &[], cfg(p, 3));
            t.run(600).unwrap();
            t
        });
        assert_same(&t, &s, "placement");
    }
}

#[test]
fn many_ticks_without_jitter_and_repeated_short_runs_stay_identical() {
    let mut s = reference(&[]);
    s.run(30_000).unwrap();
    let t = within(120, || {
        let mut t = threaded(0, 0, &[], cfg(Placement::Threads(4), 4));
        t.run(30_000).unwrap();
        t
    });
    assert_same(&t, &s, "30000 ticks");
    for round in 0..20 {
        let mut s = reference(&[]);
        s.run(50).unwrap();
        let t = within(60, move || {
            let mut t = threaded(
                round,
                5,
                &[],
                cfg(
                    Placement::Threads(1 + round as usize % 5),
                    1 + round as usize % 3,
                ),
            );
            t.run(50).unwrap();
            t
        });
        assert_same(&t, &s, &format!("round {round}"));
    }
}

#[test]
fn a_start_up_fill_and_posted_messages_reach_the_nodes_like_on_the_single_thread_bus() {
    let fill = [[0.5f32, -0.5]; 4];
    let mut s = reference(&[]);
    s.push_input(4, &fill);
    assert!(!s.post(0, 1, 2));
    s.run(200).unwrap();
    let mut t = threaded(1, 20, &[], cfg(Placement::Threads(3), 2));
    assert!(t.push_input(4, &fill));
    assert!(!t.post(0, 1, 2), "a tone takes no message");
    assert!(!t.post(99, 1, 2), "no such node");
    t.run(200).unwrap();
    assert_same(&t, &s, "with fill");
    assert_eq!(s.underruns[4], t.underruns()[4]);
    assert_eq!((t.every(4), t.every(0), t.every(99)), (2, 1, 1));
    assert!(t.node_mut(3).is_some() && t.node_mut(9).is_none());
    assert!(t.node_ns().iter().all(|n| *n > 0), "every node has timing");
}
