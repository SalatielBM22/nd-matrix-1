//! The B3 processor `0x121E2B` as hand written equations: one call is two frames.
//!
//! | Frame section | Code |
//! |---|---|
//! | first ring dot product | [`super::b3_head::head`] |
//! | eight lattice sections | [`super::proc_lat::lattice_b`] (as the Bass) |
//! | state sum, two biquads, limiter | [`super::proc_out::out_a`] (as the Bass) |
//! | first delay line, two sections | [`super::proc_lat::delay`] (as the Bass) |
//! | ring dot product, filters, shaper | [`super::b3_mid::mid`] |
//! | second delay line, two sections | [`super::proc_lat::delay`] with other addresses |
//! | mix, output stage | [`super::b3_head::mix`], [`super::proc_out::out_b`] |

//!
//! [`frame_fast`] is the same order on `f64` (`--b3-processor-fast on`, not bit identical).

use super::super::Machine;
use super::lane::{Exact, Fast};
use super::ops::{at, set2, R};
use super::proc_dot::Ptr;
use super::proc_lat::{delay, lattice_a, lattice_b, Delay, BASS_DELAY};
use super::proc_lat_fast::{delay_fast, lattice_a_fast, lattice_b_fast};
use super::proc_out::{out_a, out_b};
use super::proc_out_fast::{out_a_fast, out_b_fast};
use super::{b3_head, b3_mid, call_setup};

/// The second delay line of the B3.
///
/// VERIFIED: offsets, length and addresses = the rows of `0x121E2B` (OS v1.66), checked bit for
/// bit against the interpreter by `native::tests_b3`.
pub(super) const B3_DELAY: Delay = Delay {
    off: -24,
    len: 0x3D,
    weights: 0x9_549D,
    pairs: 30,
    lattice: 0x9_54D9,
};

/// One frame on the exact 40 bit float.
fn frame(m: &mut Machine, r: &mut R, p: &Ptr, i7: u32) {
    b3_head::head::<Exact>(m, r, p);
    lattice_b(m, r, p);
    out_a(m, r, p);
    delay(m, r, p, &BASS_DELAY);
    lattice_a(m, r, p, &BASS_DELAY);
    b3_mid::mid::<Exact>(m, r, p, i7);
    delay(m, r, p, &B3_DELAY);
    lattice_a(m, r, p, &B3_DELAY);
    b3_head::mix::<Exact>(m, r, p, i7);
    out_b(m, r, p);
}

/// [`frame`] on `f64`.
fn frame_fast(m: &mut Machine, r: &mut R, p: &Ptr, i7: u32) {
    b3_head::head::<Fast>(m, r, p);
    lattice_b_fast(m, r, p);
    out_a_fast(m, r, p);
    delay_fast(m, r, p, &BASS_DELAY);
    lattice_a_fast(m, r, p, &BASS_DELAY);
    b3_mid::mid::<Fast>(m, r, p, i7);
    delay_fast(m, r, p, &B3_DELAY);
    lattice_a_fast(m, r, p, &B3_DELAY);
    b3_head::mix::<Fast>(m, r, p, i7);
    out_b_fast(m, r, p);
}

/// One B3 processor call.
pub(super) fn proc(m: &mut Machine) {
    let p: Ptr = call_setup(m);
    let i7 = m.rd(at(p.i11, -14));
    let mut r: R = [0; 32];
    set2!(r, 15, 0xFFFF_FFE1);
    for _ in 0..2 {
        if m.native_fast {
            frame_fast(m, &mut r, &p, i7);
        } else {
            frame(m, &mut r, &p, i7);
        }
    }
    m.l[6] = 0;
}

#[cfg(test)]
mod tests {
    use super::super::tests::{dm_hash, seeded};
    use super::*;

    #[test]
    fn a_call_writes_two_output_pairs_and_advances_the_counters() {
        let run = |seed| {
            let mut m = seeded(seed);
            proc(&mut m);
            m
        };
        let m = run(6);
        assert_eq!(m.rd(0xB_33BA), 2 * 0x68);
        assert_eq!(m.rd(0xB_33BC), 4);
        assert_eq!(dm_hash(&m), dm_hash(&run(6)));
        assert_ne!(dm_hash(&m), dm_hash(&seeded(6)));
    }
}
