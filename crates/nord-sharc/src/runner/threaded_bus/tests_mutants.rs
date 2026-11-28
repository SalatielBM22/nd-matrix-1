//! Proof that the equivalence tests are not blind: two deliberate bugs of the exchange
//! (`plan::Mutation`, test builds only) must each change the result or fail the run, while the
//! unmutated bus matches the single-thread bus on the same graph.
use super::plan::Mutation;
use super::synth::reference;
use super::tests::{cfg, threaded, within};
use super::*;

const TICKS: u32 = 300;

/// The digest of the single-thread bus over the test graph.
fn single_thread_digest() -> u64 {
    let mut s = reference(&[]);
    s.run(TICKS).unwrap();
    digest(&s.host, &s.underruns, &s.node_levels)
}

/// The digest of a threaded run with `m` switched on, or the error it ended with.
fn mutated(m: Mutation, seed: u64) -> Result<u64, String> {
    let mut t = threaded(seed, 100, &[], cfg(Placement::PerNode, 3));
    t.plan.mutation = m;
    t.run(TICKS).map(|_| t.digest())
}

#[test]
fn without_a_mutation_the_same_runs_match_the_single_thread_digest() {
    within(60, || {
        let want = single_thread_digest();
        for seed in 0..3 {
            assert_eq!(mutated(Mutation::None, seed), Ok(want), "seed {seed}");
        }
    });
}

#[test]
fn summing_the_inbound_routes_in_reverse_order_changes_the_result() {
    within(60, || {
        let want = single_thread_digest();
        for seed in 0..3 {
            match mutated(Mutation::ReverseRoutes, seed) {
                Ok(d) => assert_ne!(d, want, "seed {seed}: reversed sums went unnoticed"),
                Err(e) => panic!("the reversed order only changes values, not the protocol: {e}"),
            }
        }
    });
}

#[test]
fn a_producer_wait_one_tick_short_is_caught_as_an_error_or_a_different_result() {
    within(60, || {
        let want = single_thread_digest();
        let caught = (0..8).any(|seed| match mutated(Mutation::ShortProducerWait, seed) {
            Ok(d) => d != want,
            Err(e) => e.contains("internal"),
        });
        assert!(
            caught,
            "8 jittered runs with the barrier B2 one tick short all looked fine"
        );
    });
}
