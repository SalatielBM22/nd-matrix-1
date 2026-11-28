//! `queued` and `push_input` between runs and after an early stop: the threaded bus must hold the
//! same FIFO contents as `AudioBus` whenever no run is active (review finding B1 of PR 715: the
//! last tick of a run used to stay in the rings until the next run).
use super::synth::reference;
use super::tests::{assert_same, cfg, threaded, within};
use super::*;
use crate::runner::audio_bus::AudioBus;
use std::time::Duration;

fn assert_queued(t: &ThreadedBus, s: &AudioBus, what: &str) {
    for n in 0..7 {
        assert_eq!(t.queued(n), s.queued(n), "{what}: queued({n})");
    }
}

#[test]
fn queued_and_push_input_between_chunked_runs_match_the_single_thread_bus() {
    let fill = [[0.5f32, -0.25]; 4];
    within(120, move || {
        let mut s = reference(&[]);
        // the reviewer's repro first: FX1 is node 4, 3 threads, depth 2, run(10), push, run(40)
        let mut t = threaded(1, 20, &[], cfg(Placement::Threads(3), 2));
        for (ticks, push) in [
            (10, true),
            (40, false),
            (1, true),
            (1, false),
            (7, true),
            (30, false),
        ] {
            s.run(ticks).unwrap();
            t.run(ticks).unwrap();
            assert_queued(&t, &s, &format!("after run({ticks})"));
            if push {
                s.push_input(4, &fill);
                assert!(t.push_input(4, &fill));
                assert_queued(&t, &s, "after the push");
            }
        }
        assert_same(&t, &s, "chunks with pushes");
    });
}

#[test]
fn the_fifo_contents_match_after_every_chunk_size_and_thread_count() {
    within(120, || {
        for (threads, depth) in [(1, 1), (2, 4), (7, 3)] {
            for chunk in [1u32, 2, 3, 5] {
                let mut s = reference(&[]);
                let mut t = threaded(9, 10, &[], cfg(Placement::Threads(threads), depth));
                for _ in 0..(24 / chunk) {
                    s.run(chunk).unwrap();
                    t.run(chunk).unwrap();
                    assert_queued(&t, &s, &format!("{threads} threads, chunk {chunk}"));
                }
                assert_same(&t, &s, "chunked");
            }
        }
    });
}

#[test]
fn after_an_early_stop_the_fifos_and_a_later_push_match_the_single_thread_bus() {
    let fill = [[0.125f32, 0.25]; 4];
    within(120, move || {
        let mut t = threaded(4, 15, &[], cfg(Placement::Threads(4), 4));
        let stop = t.stop_handle();
        let stopper = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(40));
            stop.stop();
        });
        let ran = t.run(5_000_000).unwrap().ticks;
        stopper.join().unwrap();
        assert!(ran > 0 && ran < 5_000_000, "stopped after {ran} ticks");
        let mut s = reference(&[]);
        s.run(ran as u32).unwrap();
        assert_queued(&t, &s, "after the stop");
        s.push_input(4, &fill);
        assert!(t.push_input(4, &fill));
        t.stop_handle().clear();
        s.run(33).unwrap();
        t.run(33).unwrap();
        assert_same(&t, &s, "push after the stop, then 33 ticks");
        assert_queued(&t, &s, "end");
    });
}
