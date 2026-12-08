//! Lane helpers of the native Bass routines: the SHARC operations of the PEx / PEy register
//! pair, written over the 40 bit values (`word << 8`) of [`super::super::f40`].
//!
//! A register file is `[u64; 32]` with `r0..r15` at `0..16` (PEx) and `s0..s15` at `16..32`
//! (PEy); the routines address it with constant indices only, so the compiler keeps it in
//! registers. Every helper applies the operation to both lanes, as one SIMD instruction does.

use super::super::f40;
use super::super::Machine;

/// Register file of the two PEs.
pub(super) type R = [u64; 32];

/// 32 bit word of a register.
#[inline(always)]
pub(super) fn w(v: u64) -> u32 {
    (v >> 8) as u32
}

/// Register value of a 32 bit word (extension zero).
#[inline(always)]
pub(super) fn big(v: u32) -> u64 {
    u64::from(v) << 8
}

#[inline(always)]
pub(super) fn fmul(a: u64, b: u64) -> u64 {
    f40::mul(a, b)
}
#[inline(always)]
pub(super) fn fadd(a: u64, b: u64) -> u64 {
    f40::add(a, b, false)
}
#[inline(always)]
pub(super) fn fsub(a: u64, b: u64) -> u64 {
    f40::add(a, b, true)
}
#[inline(always)]
pub(super) fn iadd(a: u64, b: u64) -> u64 {
    big(w(a).wrapping_add(w(b)))
}
#[inline(always)]
pub(super) fn ashift(a: u64, b: u64) -> u64 {
    big(f40::shift(w(a), w(b) as i32, true))
}
#[inline(always)]
pub(super) fn fext(a: u64, b: u64) -> u64 {
    let y = w(b);
    big(f40::fext(w(a), (y >> 6) & 63, y & 63, false))
}
#[inline(always)]
pub(super) fn fdep(a: u64, b: u64) -> u64 {
    let y = w(b);
    big(f40::fdep(w(a), (y >> 6) & 63, y & 63, false))
}
#[inline(always)]
pub(super) fn floatby(a: u64, b: u64) -> u64 {
    f40::float_by(w(a) as i32, w(b) as i32)
}
/// Fixed point multiply, signed both, fractional, rounded: the word `Rn = Rx * Ry (SSFR)`.
#[inline(always)]
pub(super) fn mulfr(a: u64, b: u64) -> u64 {
    big(f40::mult(w(a), w(b), 0, 0, 15).1)
}

/// `d = f(x, y)` on both lanes (the destination is written after both lanes are computed).
macro_rules! op2 {
    ($r:ident, $f:path, $d:expr, $x:expr, $y:expr) => {{
        let (a, b) = ($f($r[$x], $r[$y]), $f($r[16 + $x], $r[16 + $y]));
        $r[$d] = a;
        $r[16 + $d] = b;
    }};
}
pub(super) use op2;

/// `swap rA sB` (the register A of PEx with the register B of PEy).
macro_rules! swap {
    ($r:ident, $a:expr, $b:expr) => {{
        let t = $r[$a];
        $r[$a] = $r[16 + $b];
        $r[16 + $b] = t;
    }};
}
pub(super) use swap;

/// `d = x` for both lanes (`D rd = rx`).
#[allow(unused_macros)]
macro_rules! copy2 {
    ($r:ident, $d:expr, $x:expr) => {{
        $r[$d] = $r[$x];
        $r[16 + $d] = $r[16 + $x];
    }};
}
#[allow(unused_imports)]
pub(super) use copy2;

/// Both lanes set to the word `v` (`D rd = v`).
macro_rules! set2 {
    ($r:ident, $d:expr, $v:expr) => {{
        $r[$d] = (($v as u32) as u64) << 8;
        $r[16 + $d] = (($v as u32) as u64) << 8;
    }};
}
pub(super) use set2;

/// Loads the word pair at `a` into register `d` (PEx) and its twin (PEy).
#[inline(always)]
pub(super) fn ldp(m: &Machine, r: &mut R, d: usize, a: u32) {
    r[d] = big(m.rd(a));
    r[16 + d] = big(m.rd(a.wrapping_add(1)));
}

/// Loads the word at `a` into both lanes of register `d` (broadcast).
#[inline(always)]
pub(super) fn ldb(m: &Machine, r: &mut R, d: usize, a: u32) {
    let v = big(m.rd(a));
    r[d] = v;
    r[16 + d] = v;
}

/// Stores register `s` (PEx) at `a` and its twin (PEy) at `a + 1`.
#[inline(always)]
pub(super) fn stp(m: &mut Machine, r: &R, s: usize, a: u32) {
    m.wr(a, w(r[s]));
    m.wr(a.wrapping_add(1), w(r[16 + s]));
}

/// Circular index of a `len` word buffer from `base`, after a forward step.
#[inline(always)]
pub(super) fn circ(a: u32, base: u32, len: u32) -> u32 {
    if a >= base + len {
        a - len
    } else {
        a
    }
}

#[inline(always)]
pub(super) fn iand(a: u64, b: u64) -> u64 {
    big(w(a) & w(b))
}
#[inline(always)]
pub(super) fn fabs(a: u64, _b: u64) -> u64 {
    f40::abs(a)
}
/// `clip Rx by Ry` (fixed point): `x` limited to `+-|y|`.
#[inline(always)]
pub(super) fn iclip(a: u64, b: u64) -> u64 {
    let lim = i64::from(w(b) as i32).abs();
    big(i64::from(w(a) as i32).clamp(-lim, lim) as u32)
}
/// `Rn = Rx * Ry (SSI)`: the low word of the signed integer product.
#[inline(always)]
pub(super) fn muli(a: u64, b: u64) -> u64 {
    big(f40::mult(w(a), w(b), 0, 0, 3).1)
}

/// The register `d` of both lanes loaded with the words at `a` (PEy first) and `a + 1`: the form
/// `LD s<d>` of the firmware, which fills the twin register with the next word.
#[inline(always)]
pub(super) fn ldp_swapped(m: &Machine, r: &mut R, d: usize, a: u32) {
    r[16 + d] = big(m.rd(a));
    r[d] = big(m.rd(a.wrapping_add(1)));
}

/// Stores register `s` of PEy at `a` and the twin (PEx) at `a + 1`.
#[inline(always)]
pub(super) fn stp_swapped(m: &mut Machine, r: &R, s: usize, a: u32) {
    m.wr(a, w(r[16 + s]));
    m.wr(a.wrapping_add(1), w(r[s]));
}

/// Forward step of a circular index with base `b` and length `l` (`l == 0`: linear).
#[inline(always)]
pub(super) fn wrapf(a: u32, b: u32, l: u32) -> u32 {
    if l != 0 && a >= b.wrapping_add(l) {
        a.wrapping_sub(l)
    } else {
        a
    }
}

/// `fext` with the field of the tail mix (`len 7, pos 25`, sign extended).
#[inline(always)]
pub(super) fn fext_i(a: u64, _b: u64) -> u64 {
    big(f40::fext(w(a), 7, 25, true))
}
/// `fdep` with the field of the tail mix (`len 25, pos 6`).
#[inline(always)]
pub(super) fn fdep_i(a: u64, _b: u64) -> u64 {
    big(f40::fdep(w(a), 25, 6, false))
}

#[inline(always)]
pub(super) fn fpass(a: u64, _b: u64) -> u64 {
    f40::pass(a)
}

/// The address `base + off` (a signed offset of the listing).
#[inline(always)]
pub(super) fn at(base: u32, off: i32) -> u32 {
    base.wrapping_add(off as u32)
}

/// Index step of a circular buffer (`base`, `len`) by `step` words in either direction.
#[inline(always)]
pub(super) fn circ_step(a: u32, step: i32, base: u32, len: u32) -> u32 {
    let a = i64::from(a) + i64::from(step);
    let (b, n) = (i64::from(base), i64::from(len));
    (if n == 0 {
        a
    } else if a >= b + n {
        a - n
    } else if a < b {
        a + n
    } else {
        a
    }) as u32
}

/// `Rd = Rd` pair copy with the lanes crossed: `D rd = sx` (PEx gets the PEy register, PEy the
/// PEx register).
macro_rules! cross {
    ($r:ident, $d:expr, $x:expr) => {{
        let (a, b) = ($r[16 + $x], $r[$x]);
        $r[$d] = a;
        $r[16 + $d] = b;
    }};
}
pub(super) use cross;

/// Two ALU items of one instruction (multiplier and ALU): both read the old registers.
macro_rules! op22 {
    ($r:ident, $f:path, $d:expr, $x:expr, $y:expr; $g:path, $e:expr, $u:expr, $v:expr) => {{
        let (a0, a1) = ($f($r[$x], $r[$y]), $f($r[16 + $x], $r[16 + $y]));
        let (b0, b1) = ($g($r[$u], $r[$v]), $g($r[16 + $u], $r[16 + $v]));
        $r[$d] = a0;
        $r[16 + $d] = a1;
        $r[$e] = b0;
        $r[16 + $e] = b1;
    }};
}
pub(super) use op22;

/// Biased exponent field of a float word.
#[inline(always)]
pub(super) fn ex(v: u32) -> u32 {
    (v >> 23) & 0xFF
}

/// `acc + x * y` of one lane for float words `x` and `y` (extension zero), skipping the work
/// when it provably changes nothing: a zero factor (exponent 0, whatever the fraction) with a
/// finite partner gives a zero product, and a finite non zero `acc` plus a zero is `acc`
/// itself (the sum is rounded to the 32 bit significand it already has). Any other case, among
/// them `acc` zero (the sign of a zero sum depends on both zeros) or an Inf / NaN factor, is
/// the full multiply and add.
#[inline(always)]
pub(super) fn mac(acc: u64, x: u32, y: u32) -> u64 {
    let (ex_, ey) = (ex(x), ex(y));
    let ea = ((acc >> 31) & 0xFF) as u32;
    if (ex_ == 0 || ey == 0) && ex_ != 255 && ey != 255 && ea != 0 && ea != 255 {
        acc
    } else {
        f40::add(acc, f40::mul(big(x), big(y)), false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mac_skips_only_what_the_full_multiply_add_leaves_unchanged() {
        let mut s = 0x1234_5678_9ABC_DEF1_u64;
        let specials = [
            0u32,
            0x8000_0000,
            0x0000_0001,
            0x007F_FFFF,
            0x7F80_0000,
            0xFF80_0000,
            0x7FC0_0000,
        ];
        for _ in 0..20_000 {
            let r = next(&mut s);
            // acc: any value, a normal number about half of the time
            let acc = if r & 1 == 0 {
                (r >> 8) & 0xFF_FFFF_FFFF
            } else {
                big(((r >> 9) as u32 & 0x807F_FFFF) | (100 + ((r >> 40) % 40) as u32) << 23)
            };
            let pick = |q: u64| {
                if q & 3 == 0 {
                    specials[(q >> 2) as usize % specials.len()]
                } else {
                    (q >> 8) as u32
                }
            };
            let (x, y) = (pick(next(&mut s)), pick(next(&mut s)));
            let full = f40::add(acc, f40::mul(big(x), big(y)), false);
            assert_eq!(mac(acc, x, y), full, "acc {acc:#x} x {x:#x} y {y:#x}");
        }
    }

    #[test]
    fn words_and_integer_ops_wrap_like_the_core() {
        assert_eq!(w(big(0xDEAD_BEEF)), 0xDEAD_BEEF);
        assert_eq!(w(iadd(big(u32::MAX), big(2))), 1);
    }

    fn next(s: &mut u64) -> u64 {
        *s ^= *s << 13;
        *s ^= *s >> 7;
        *s ^= *s << 17;
        *s
    }
}
