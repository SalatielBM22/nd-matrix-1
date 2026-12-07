//! Section 5 and 6 of the processor: the two filter chains, the last ladder and the output stage.
//!
//! Dataflow of the firmware routine (`docs/research/organ-farfisa-bass.md` s22), see
//! [`super::mix`] for the conventions. Chain 1 has four sections (lattice table 0) or five
//! (table 1), chain 2 has three; the table is chosen per frame by the lattice flag word.

use super::lane::{add, add2, bc, mul, mul2, pass2, sub, sub2, Win, F, P};

/// The `0.998` DC constant (see [`super::mix`]).
const DC: F = 0x3F7F_6944 << 8;

/// Words per section in the coefficient table and the state block.
const COEF_STRIDE: u32 = 10;
const STATE_STRIDE: u32 = 4;

/// One chain section on a pair: `y = x a0 + s0`, `s0' = (s1 + x a1) - b1 y`, `s1' = x a2 - b2 y`.
/// `cb` is the section's first coefficient word, `sb` its first state word. Returns `pass(y)`.
#[inline(always)]
fn section(w: &mut Win, x: P, cb: u32, sb: u32) -> P {
    let p0 = mul2(x, w.pair(cb));
    let p1 = mul2(x, w.pair(cb + 2));
    let p2 = mul2(x, w.pair(cb + 4));
    let y = add2(p0, w.pair(sb));
    let s0 = sub2(add2(w.pair(sb + 2), p1), mul2(w.pair(cb + 6), y));
    let s1 = sub2(p2, mul2(w.pair(cb + 8), y));
    w.put_pair(sb, s0);
    w.put_pair(sb + 2, s1);
    pass2(y)
}

/// `n` sections from coefficient word `cb` and state word `sb`, fed with `x`.
#[inline(always)]
fn chain(w: &mut Win, mut x: P, cb: u32, sb: u32, n: u32) -> P {
    for k in 0..n {
        x = section(w, x, cb + COEF_STRIDE * k, sb + STATE_STRIDE * k);
    }
    x
}

/// The lattice table of a frame: `(coefficients, states, sections, gain word)` of chain 1.
/// VERIFIED: the two tables of the image (`0xC27E8` / `0xC2860` and `0xC2810` / `0xC2870`), the
/// section counts from the stores of the oracle trace (4 and 5), the gains `0xC27E2` / `0xC27E4`.
const fn table(flag: bool) -> (u32, u32, u32, u32) {
    if flag {
        (0xC_2810, 0xC_2870, 5, 0xC_27E4)
    } else {
        (0xC_27E8, 0xC_2860, 4, 0xC_27E2)
    }
}

/// Chain 1 and chain 2 on the stage output `o`; their outputs are stored (`0xC2C30`, `0xC2C32`) and
/// read back by [`output`] from memory, so they reach it as 32 bit words (the firmware reloads
/// them: the 8 extension bits of the registers are lost, VERIFIED by the one frame oracle test).
pub(super) fn chains(w: &mut Win, o: P, flag: bool) {
    let (cb, sb, n, gain) = table(flag);
    let c1 = chain(w, pass2(o), cb, sb, n);
    let out1 = mul2(c1, w.pair(gain));
    w.put_pair(0xC_2C30, out1);
    let c2 = chain(w, pass2(o), 0xC_2842, 0xC_2884, 3);
    let out2 = mul2(c2, w.pair(0xC_27E6));
    w.put_pair(0xC_2C32, out2);
}

/// The last ladder: four stages fed with the PEy word of `gb` as stored at `0xC2C23` (a broadcast
/// reload, so a 32 bit word); its new head is stored at `0xC2C34`.
pub(super) fn last_ladder(w: &mut Win) {
    let x = w.bcast(0xC_2C23);
    let q0 = mul2(w.pair(0xC_293C), x);
    let y = add2(q0, w.pair(0xC_2CDA));
    let n0 = sub2(mul2(y, w.pair(0xC_293E)), q0);
    let n1 = sub2(
        mul2(w.pair(0xC_2940), w.pair(0xC_2CDC)),
        mul2(w.pair(0xC_2942), y),
    );
    let n2 = sub2(
        mul2(w.pair(0xC_2944), w.pair(0xC_2CDE)),
        mul2(w.pair(0xC_2946), n1),
    );
    let n3 = sub2(
        mul2(w.pair(0xC_2948), w.pair(0xC_2C34)),
        mul2(w.pair(0xC_294A), n2),
    );
    w.put_pair(0xC_2CDA, n0);
    w.put_pair(0xC_2CDE, n2);
    w.put_pair(0xC_2CDC, n1);
    w.put_pair(0xC_2C34, n3);
}

/// The output stage: mixes the stored `z` (`0xC2C2F`), chain outputs (`0xC2C30..33`) and ladder
/// head (`0xC2C34`) with the stream `0xC2CD4..`, runs the DC blocking steps and returns the frame's
/// output pair. Every input is a word reloaded from memory (see [`chains`]).
pub(super) fn output(w: &mut Win) -> P {
    let (z, out1, out2, tail) = (
        w.f(0xC_2C2F),
        w.pair(0xC_2C30),
        w.pair(0xC_2C32),
        w.f(0xC_2C34),
    );
    let a = mul2(w.pair(0xC_2CD4), [z, out1[0]]);
    let b = mul2(w.pair(0xC_2CD6), [out1[1], out2[0]]);
    let c = mul2(w.pair(0xC_2CD8), [out2[1], tail]);
    let m = add2(add2(a, b), c);
    let w7 = add(m[0], m[1]);
    let d0 = sub2(w.pair(0xC_2CD4), w.pair(0xC_2CCE));
    let d1 = sub2(w.pair(0xC_2CD6), w.pair(0xC_2CD0));
    let d2 = sub2(w.pair(0xC_2CD8), w.pair(0xC_2CD2));
    let e1 = mul(w.f(0xC_2C42), w.f(0xC_2C41));
    let p = mul2(w.pair(0xC_294C), bc(w7));
    let q = add2(p, w.bcast(0xC_2C3E));
    let r = mul2(q, w.pair(0xC_294E));
    let s = sub(add(e1, w.f(0xC_2C40)), mul(w.f(0xC_2C40), w.f(0xC_2C41)));
    let n0 = add2(w.pair(0xC_2CCE), mul2(d0, bc(DC)));
    let n1 = add2(w.pair(0xC_2CD0), mul2(d1, bc(DC)));
    let n2 = add2(w.pair(0xC_2CD2), mul2(d2, bc(DC)));
    let t = mul(add(q[0], q[0]), s);
    let t1 = mul(add(q[1], q[1]), s);
    let out = mul2([t, t1], w.pair(0xC_2C44));
    w.put_pair(0xC_2CD4, n0);
    w.put_pair(0xC_2C3E, sub2(r, p));
    w.put_pair(0xC_2C42, bc(s));
    w.put_pair(0xC_2CD6, n1);
    w.put_pair(0xC_2CD8, n2);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: F = 0x3F80_0000 << 8;

    #[test]
    fn a_section_with_a0_one_adds_its_state_and_updates_it() {
        let mut w = Win::zeroed();
        w.set_word(0xC_2920, 0x3F80_0000); // a0 of lane x
        w.set_word(0xC_2921, 0x3F80_0000); // a0 of lane y
        w.set_word(0xC_2C20, 0x3F00_0000); // state s0 = 0.5 on lane x
        let y = section(&mut w, [ONE, ONE], 0xC_2920, 0xC_2C20);
        assert_eq!(y[0], pass2([add(ONE, 0x3F00_0000 << 8), 0])[0]);
        assert_eq!(y[1], ONE);
        // all other coefficients are zero: s0 and s1 become zero
        assert_eq!(w.pair(0xC_2C20), [0, 0]);
    }

    #[test]
    fn a_silent_window_gives_silent_chains_and_output_for_both_tables() {
        for flag in [false, true] {
            let mut w = Win::zeroed();
            chains(&mut w, [0, 0], flag);
            last_ladder(&mut w);
            assert_eq!(output(&mut w), [0, 0], "flag {flag}");
        }
    }
}
