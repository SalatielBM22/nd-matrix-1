//! Two lane (PEx, PEy) 40 bit float helpers and the DM window of the native Farfisa processor.
//!
//! A lane pair `[x, y]` is what one SIMD instruction of the firmware routine works on: element
//! 0 is the word at an even address, element 1 the next word. Every operation is the rounding
//! of [`crate::organ::b3_bass_fw::f40`] (VERIFIED against the SHARC by the oracle tests of
//! `farfisa_fw`), applied per lane.

use crate::organ::b3_bass_fw::f40;

/// A 40 bit float (`word << 8`).
pub(super) type F = u64;
/// One value per PE.
pub(super) type P = [F; 2];

/// First word of the DM window the processor reads and writes (parameters, tables, states).
///
/// VERIFIED: the words the oracle trace touches lie in `0xC27E0..0xC2E20` (the KEEP range of
/// `image.rs`), checked by the whole window comparison of `native::tests` after every call.
pub(super) const BASE: u32 = 0xC_27E0;
/// Words of the window (`0xC27E0..0xC2E20`).
pub(super) const LEN: usize = 0x640;

#[inline(always)]
pub(super) fn mul(a: F, b: F) -> F {
    f40::mul(a, b)
}
#[inline(always)]
pub(super) fn add(a: F, b: F) -> F {
    f40::add(a, b, false)
}
#[inline(always)]
pub(super) fn sub(a: F, b: F) -> F {
    f40::add(a, b, true)
}
#[inline(always)]
pub(super) fn mul2(a: P, b: P) -> P {
    [mul(a[0], b[0]), mul(a[1], b[1])]
}
#[inline(always)]
pub(super) fn add2(a: P, b: P) -> P {
    [add(a[0], b[0]), add(a[1], b[1])]
}
#[inline(always)]
pub(super) fn sub2(a: P, b: P) -> P {
    [sub(a[0], b[0]), sub(a[1], b[1])]
}
#[inline(always)]
pub(super) fn pass2(a: P) -> P {
    [f40::pass(a[0]), f40::pass(a[1])]
}
/// The same value on both lanes.
#[inline(always)]
pub(super) fn bc(v: F) -> P {
    [v, v]
}
/// `x + y` of a pair (the firmware's lane sum: both PEs add the two values).
#[inline(always)]
pub(super) fn lane_sum(p: P) -> F {
    add(p[0], p[1])
}

/// The DM window as 32 bit words, read and written as 40 bit floats.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(in crate::organ::farfisa_fw) struct Win(pub(in crate::organ::farfisa_fw) Box<[u32; LEN]>);

impl Win {
    pub(super) fn zeroed() -> Self {
        Self(
            vec![0; LEN]
                .into_boxed_slice()
                .try_into()
                .expect("window length"),
        )
    }
    #[inline(always)]
    pub(super) fn word(&self, a: u32) -> u32 {
        self.0[(a - BASE) as usize]
    }
    #[inline(always)]
    pub(super) fn set_word(&mut self, a: u32, w: u32) {
        self.0[(a - BASE) as usize] = w;
    }
    /// The float word at `a`.
    #[inline(always)]
    pub(super) fn f(&self, a: u32) -> F {
        u64::from(self.word(a)) << 8
    }
    /// Words `a` (PEx) and `a + 1` (PEy).
    #[inline(always)]
    pub(super) fn pair(&self, a: u32) -> P {
        [self.f(a), self.f(a + 1)]
    }
    /// The word at `a` on both lanes (a broadcast access).
    #[inline(always)]
    pub(super) fn bcast(&self, a: u32) -> P {
        bc(self.f(a))
    }
    #[inline(always)]
    pub(super) fn put(&mut self, a: u32, v: F) {
        self.set_word(a, (v >> 8) as u32);
    }
    /// Stores the lanes to `a` and `a + 1`.
    #[inline(always)]
    pub(super) fn put_pair(&mut self, a: u32, p: P) {
        self.put(a, p[0]);
        self.put(a + 1, p[1]);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pairs_and_broadcasts_read_and_write_the_window() {
        let mut w = Win::zeroed();
        w.set_word(0xC_2800, 0x3F80_0000);
        w.put_pair(0xC_2802, [0x3F80_0000 << 8, 0x4000_0000 << 8]);
        assert_eq!(w.f(0xC_2800), 0x3F80_0000 << 8);
        assert_eq!(w.pair(0xC_2802), [0x3F80_0000 << 8, 0x4000_0000 << 8]);
        assert_eq!(w.bcast(0xC_2800), [0x3F80_0000 << 8; 2]);
        assert_eq!(w.word(0xC_2803), 0x4000_0000);
    }

    #[test]
    fn lane_ops_follow_the_scalar_rounding() {
        let one = 0x3F80_0000u64 << 8;
        let two = 0x4000_0000u64 << 8;
        assert_eq!(add2([one, two], [one, one]), [two, add(two, one)]);
        assert_eq!(sub2([two, one], [one, one]), [one, 0]);
        assert_eq!(mul2([two, two], [two, one]), [mul(two, two), two]);
        assert_eq!(lane_sum([one, one]), two);
        assert_eq!(bc(one), [one, one]);
        // a denormal (exponent 0, fraction set) reads as zero
        assert_eq!(pass2([one, 0x1234]), [one, 0]);
    }
}
