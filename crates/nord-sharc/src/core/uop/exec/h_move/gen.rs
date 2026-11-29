//! Generators of the tests of the fused and conditional kinds: random type 3, 4 and 5 instructions
//! with a compute field or a condition, steered like `support::rand_insn`.
//!
//! OWNER: W2-DRIVE (perf rounds 1 and 2), test build only.
use super::support::{patch, rand_insn};
use crate::core::uop::verify::gen::Rng;
use crate::visa::{word48, Kind};

/// A random type 3a, 4a or 5a instruction (the forms with a compute field) with `compute` in bits
/// 22..0, steered like [`rand_insn`] otherwise: unconditional, registers below the system ones.
pub(super) fn rand_with_compute(rng: &mut Rng, compute: u32) -> Vec<u16> {
    let p = rand_insn(rng, &[Kind::T3a, Kind::T4a, Kind::T5a]);
    let w = patch(word48(&[p[0], p[1], p[2]]), 22, 0, u64::from(compute));
    vec![(w >> 32) as u16, (w >> 16) as u16, w as u16]
}

/// A random type 3 or 4 transfer (any of 3a, 3b, 4a, 4b) with `IF cond` drawn from the 31 real
/// conditions (`cond` TRUE is the plain form), no compute, steered like [`rand_insn`] otherwise.
pub(super) fn rand_conditional(rng: &mut Rng) -> Vec<u16> {
    let p = rand_insn(rng, &[Kind::T3a, Kind::T3b, Kind::T4a, Kind::T4b]);
    let mut q = [0u16; 3];
    q[..p.len()].copy_from_slice(&p);
    let w = patch(word48(&q), 37, 33, u64::from(rng.below(31)));
    [(w >> 32) as u16, (w >> 16) as u16, w as u16][..p.len()].to_vec()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::visa::bits;

    #[test]
    fn the_generators_draw_the_forms_they_name() {
        let mut rng = Rng::new(3);
        for _ in 0..200 {
            let p = rand_with_compute(&mut rng, 0x12_3456);
            let w = word48(&[p[0], p[1], p[2]]);
            assert_eq!(bits(w, 22, 0), 0x12_3456, "{p:x?}");
            let q = rand_conditional(&mut rng);
            let mut r = [0u16; 3];
            r[..q.len()].copy_from_slice(&q);
            assert!(bits(word48(&r), 37, 33) < 31, "{q:x?}: IF cond, never TRUE");
        }
    }
}
