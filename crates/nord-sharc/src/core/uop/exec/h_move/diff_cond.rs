//! Differentials of the conditional transfers (`cond.rs`): random type 3 and 4 instructions with
//! `IF cond` are lowered by `MoveFamily`, run through the real handler table and compared with
//! `Core::step` on the same state (`support::run`), in scalar and SIMD mode, with random flags on
//! both elements so every condition holds on one, both or neither. The tests show what they
//! reached, so one that stopped exercising the conditional kinds fails instead of passing empty.
//!
//! OWNER: W2-DRIVE (perf round 2), test build only.
use super::gen::rand_conditional;
use super::layout::{conditional_of, COND_XFER_BASE};
use super::support::run;
use crate::core::uop::types::{Exit, UopKind};
use crate::core::uop::verify::gen::Rng;
use std::collections::BTreeSet;

#[test]
fn every_conditional_kind_equals_the_interpreter_on_random_states() {
    let mut rng = Rng::new(0xC04D_0001);
    let (mut kinds, mut taken, mut plain_taken) = (BTreeSet::new(), 0u32, 0u32);
    let mut exits = BTreeSet::new();
    for k in 0..4000u64 {
        let p = rand_conditional(&mut rng);
        let simd = k % 2 == 1;
        let r = run(&p, 5_000 + k, simd, k % 7 == 0, &|_| {});
        assert_eq!(r.diff, None, "{p:x?} simd {simd} seed {}", 5_000 + k);
        if !r.taken {
            continue;
        }
        let h = r.uops[0].h;
        if h >= COND_XFER_BASE {
            taken += 1;
            kinds.insert(h);
            exits.extend(r.exit.map(|e| e as u32));
            assert_eq!(conditional_of(UopKind(h - 0x80)).map(|k| k.0), Some(h));
        } else {
            plain_taken += 1; // `IF TRUE` drawn by the steering: the plain kind
        }
    }
    assert!(
        taken > 1500,
        "{taken} conditional uops ran ({plain_taken} plain)"
    );
    assert!(
        kinds.len() >= 14,
        "{} conditional kinds: {kinds:x?}",
        kinds.len()
    );
    assert!(exits.contains(&(Exit::Ok as u32)), "{exits:?}");
}
