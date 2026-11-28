//! The integer edges of the fixed-point unit as a start state (`Prep::int_edges`).
//!
//! OWNER: W3-FUZZ. Split out of `state.rs` (P11).
use crate::core::uop::verify::gen::Rng;
use crate::core::Core;

/// The 32-bit integer values where the fixed-point ALU and the multiplier change behaviour: zero,
/// one, two and three and their negatives (rounding ties of the average, `x + y` odd), the extremes
/// and their neighbours (saturation and wrap on add, subtract, negate and absolute value), half of
/// the range and its neighbours (the sum of two of them overflows), the 16-bit boundaries (the
/// product of two of them reaches the 32-bit and 64-bit edges). ASSUMED: the list is a plain one,
/// built from the places `core/fixed_alu.rs` tests; a boundary it misses is a gap of this fuzz.
pub(super) const INT_EDGES: [u32; 24] = [
    0,
    1,
    2,
    3,
    u32::MAX,
    u32::MAX - 1,
    u32::MAX - 2,
    0x7FFF_FFFF,
    0x7FFF_FFFE,
    0x8000_0000,
    0x8000_0001,
    0x8000_0002,
    0x4000_0000,
    0x3FFF_FFFF,
    0x4000_0001,
    0xC000_0000,
    0xBFFF_FFFF,
    0xC000_0001,
    0x0000_FFFF,
    0x0001_0000,
    0xFFFF_0000,
    0x0000_8000,
    0xFFFF_8000,
    0xFFFF_7FFF,
];

/// Puts [`INT_EDGES`] into the data registers of PEx and PEy (a small signed value a quarter of the
/// time, so ties and carries meet too) and sets or clears ALUSAT by a coin. The registers keep the
/// float extension `fill_state` gave them: it now belongs to an older value (a stale extension),
/// a state the interpreter reaches too.
pub(super) fn fill_int_edges(c: &mut Core, rng: &mut Rng) {
    for r in c.r.iter_mut().chain(c.s.iter_mut()) {
        *r = if rng.below(4) == 0 {
            (rng.below(17) as i32 - 8) as u32
        } else {
            INT_EDGES[rng.below(INT_EDGES.len() as u32) as usize]
        };
    }
    let alusat = crate::core::float::MODE1_ALUSAT;
    c.mode1 = (c.mode1 & !alusat) | (alusat * rng.below(2));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::uop::fuzz::state::{prepare, Prep};

    fn built(seed: u64, prep: &Prep) -> Core {
        let mut c = Core::new(&[]);
        prepare(&mut c, seed, prep);
        c
    }

    #[test]
    fn the_integer_edges_reach_both_alusat_settings_and_the_boundaries_a_float_fill_never_does() {
        let prep = Prep {
            int_edges: true,
            ..Prep::default()
        };
        let (mut on, mut off, mut min_max) = (0, 0, 0);
        for seed in 0..64 {
            let c = built(seed, &prep);
            if c.mode1 & crate::core::float::MODE1_ALUSAT != 0 {
                on += 1;
            } else {
                off += 1;
            }
            let has = |v: u32| c.r.iter().chain(&c.s).any(|r| *r == v);
            min_max += usize::from(has(0x8000_0000) && has(0x7FFF_FFFF));
        }
        assert!(on > 16 && off > 16, "ALUSAT on {on}, off {off}");
        assert!(
            min_max > 8,
            "both extremes together in {min_max} of 64 states"
        );
        // the plain fill reaches the extremes together in almost no state
        let plain = (0..64)
            .filter(|s| {
                let c = built(*s, &Prep::default());
                c.r.contains(&0x8000_0000) && c.r.contains(&0x7FFF_FFFF)
            })
            .count();
        assert!(plain < min_max, "{plain} against {min_max}");
        assert!(INT_EDGES
            .iter()
            .all(|e| INT_EDGES.iter().filter(|f| *f == e).count() == 1));
    }
}
