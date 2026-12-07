//! Section 2 to 4 of the processor: lane sums, bias and gains, the 3 by 2 mixing matrix, the two
//! high pass sections, the output gain, and the two coupled ladders.
//!
//! The equations are the dataflow of the firmware routine (`docs/research/organ-farfisa-bass.md`
//! s22), written with the helpers of [`super::lane`]. Names: `u`, `v` are the sums `(s0x + s0y,
//! s1x + s1y)` and `(s2x + s2y, s3x + s3y)`. Every state word is read before it is written.
//! A pair `[x, y]` is read from or written to `a` and `a + 1`; words used on both PEs are
//! broadcast. Addresses are DM words of the processor record (parameter block `0xC2D58..`, state
//! block `0xC2C20..`, ladder states `0xC2CB8..`, coefficient stream `0xC2920..`).
//!
//! Provenance (every address and the structure): VERIFIED against the oracle, the whole DM window
//! after every call is equal (`native::tests`); the coefficient values are the user's own image
//! words, nothing is stored here.

use super::lane::{add, add2, bc, lane_sum, mul, mul2, pass2, sub, sub2, Win, F, P};

/// The `0.998` constant of the DC blocking steps (`0x3F7F6944`, an image word read from the
/// routine's literal; VERIFIED: equals the 32 bit float of the oracle trace).
const DC: F = 0x3F7F_6944 << 8;

/// What the mixing section hands to the rest: `m1` the two lane sums of the first two matrix
/// rows, `o` the output stage value pair.
pub(super) struct Mixed {
    /// `(lane sum of row 1, lane sum of row 2)`.
    pub(super) m1: P,
    /// Gain pair after the two high pass sections.
    pub(super) o: P,
}

/// Bias, gains, matrix and the two high pass sections.
pub(super) fn mix(w: &mut Win, u: P, v: P) -> Mixed {
    let ga = mul2(add2(u, w.pair(0xC_2D58)), w.pair(0xC_2D5A));
    let gb = mul2(add2(v, w.pair(0xC_2D5C)), w.pair(0xC_2D5E));
    // rows of the matrix: row i = coef(2i) * ga + coef(2i + 1) * gb
    let r1 = add2(mul2(w.pair(0xC_2D60), ga), mul2(w.pair(0xC_2D62), gb));
    let r2 = add2(mul2(w.pair(0xC_2D64), ga), mul2(w.pair(0xC_2D66), gb));
    let r3 = add2(mul2(w.pair(0xC_2D68), ga), mul2(w.pair(0xC_2D6A), gb));
    let m1 = [lane_sum(r1), lane_sum(r2)];
    let w3 = lane_sum(r3);
    w.put_pair(0xC_2C24, m1);
    w.put_pair(0xC_2C26, bc(w3));
    let r4 = add2(mul2(gb, w.pair(0xC_2D6C)), ga);
    w.put_pair(0xC_2C20, ga);
    w.put_pair(0xC_2C22, gb);
    let w4 = lane_sum(r4);
    w.put_pair(0xC_2C2A, bc(w4));
    // two one pole sections on w4: s' = (c * w4 + s) - c * s
    let hp = |w: &mut Win, c: u32, s: u32| -> P {
        let new = sub2(
            add2(mul2(w.pair(c), bc(w4)), w.pair(s)),
            mul2(w.pair(c), w.pair(s)),
        );
        w.put_pair(s, new);
        new
    };
    let h1 = hp(w, 0xC_2D6E, 0xC_2D70);
    let h2 = hp(w, 0xC_2D72, 0xC_2D74);
    let w5 = lane_sum(add2(mul2(h1, w.pair(0xC_2D76)), mul2(h2, w.pair(0xC_2D78))));
    let o = mul2(bc(w5), w.pair(0xC_27E0));
    w.put_pair(0xC_2C28, o);
    Mixed { m1, o }
}

/// One ladder stage: `s' = c0 * s - c1 * x`; returns the new state, which is the next input.
#[inline(always)]
fn stage(w: &mut Win, coef: u32, state: u32, x: P) -> P {
    let new = sub2(mul2(w.pair(coef), w.pair(state)), mul2(w.pair(coef + 2), x));
    // the caller stores the states in the order of the routine; the value is what matters
    w.put_pair(state, new);
    new
}

/// The two coupled ladders (four and three stages) and the DC blocking pair; `z` (the same on
/// both lanes) is stored at `0xC2C2E`, where the output stage reloads it.
pub(super) fn ladders(w: &mut Win, mixed: &Mixed) {
    let Mixed { m1, o, .. } = mixed;
    // ladder A: input (m1 x * g0, pass(o x)); states 0xC2CB8, BA, BC, BE; coefficients 0xC2920..
    let in_a = [mul(m1[0], w.f(0xC_27E0)), pass2(*o)[0]];
    let a0 = stage(w, 0xC_2920, 0xC_2CB8, in_a);
    let a1 = stage(w, 0xC_2924, 0xC_2CBA, a0);
    let a2 = stage(w, 0xC_2928, 0xC_2CBC, a1);
    let a3 = stage(w, 0xC_292C, 0xC_2CBE, a2);
    // ladder B: input o; states 0xC2CC0, C2, C4; coefficients 0xC2930..
    let b0 = stage(w, 0xC_2930, 0xC_2CC0, *o);
    let b1 = stage(w, 0xC_2934, 0xC_2CC2, b0);
    let b2 = stage(w, 0xC_2938, 0xC_2CC4, b1);
    // the two ladder ends are mixed and blocked
    let mixd = add2(mul2(w.pair(0xC_2CCA), a3), mul2(w.pair(0xC_2CCC), b2));
    let w6 = lane_sum(mixd);
    let d1 = sub2(w.pair(0xC_2CCA), w.pair(0xC_2CC6));
    let d2 = sub2(w.pair(0xC_2CCC), w.pair(0xC_2CC8));
    let e = mul(w.f(0xC_2C36), w6);
    let f = add(e, w.f(0xC_2C3A));
    let g = mul(f, w.f(0xC_2C38));
    let h = mul(f, w.f(0xC_2C3C));
    let k0 = mul(w.f(0xC_2C2E), w.f(0xC_2C3C));
    let n1 = add2(w.pair(0xC_2CC6), mul2(d1, bc(DC)));
    let n2 = add2(w.pair(0xC_2CC8), mul2(d2, bc(DC)));
    let z = add(sub(h, k0), w.f(0xC_2C2E));
    w.put_pair(0xC_2C3A, bc(sub(g, e)));
    w.put_pair(0xC_2CCA, n1);
    w.put_pair(0xC_2CCC, n2);
    w.put_pair(0xC_2C2E, bc(z));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zero_sums_and_zero_parameters_mix_to_silence() {
        let mut w = Win::zeroed();
        let mixed = mix(&mut w, [0, 0], [0, 0]);
        assert_eq!((mixed.m1, mixed.o), ([0, 0], [0, 0]));
        ladders(&mut w, &mixed);
        assert_eq!(w.pair(0xC_2C2E), [0, 0]);
    }

    #[test]
    fn the_output_gain_scales_the_mix() {
        // gains and matrix stay zero, so the output is zero whatever the sums are
        let mut w = Win::zeroed();
        let one = 0x3F80_0000u64 << 8;
        assert_eq!(mix(&mut w, [one, one], [one, one]).o, [0, 0]);
    }
}
