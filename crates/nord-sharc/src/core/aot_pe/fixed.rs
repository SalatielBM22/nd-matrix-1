//! Fixed-point ALU ops of a [`Pe`] (`Core::fixed_result`, `fixed_add` / `fixed_sub`, `fixed_alu`).
use super::Pe;

/// STKY bit AOS: fixed-point overflow.
const STKY_AOS: u32 = 1 << 2;

impl Pe<'_> {
    /// `Core::fixed_result`: `Rn = r` with the five fixed-point flags (and AI cleared).
    #[inline(always)]
    fn fixed_result(&mut self, n: u8, r: u32, ac: bool, av: bool) {
        let n = usize::from(n);
        self.r[n] = r;
        self.lo[n] = 0;
        self.set_alu_flags((r == 0, (r as i32) < 0, av, ac, false, false));
        if av {
            self.sticky |= STKY_AOS;
        }
    }

    /// `Core::fixed_add` / `fixed_sub` (`Rx + Ry + cin`, or `Rx + !Ry + cin`) with ALUSAT.
    #[inline(always)]
    fn fixed_addsub(&mut self, n: u8, x: u32, y: u32, cin: u64, sub: bool) {
        let (yy, ey) = if sub {
            (u64::from(!y), -i64::from(y as i32) - 1)
        } else {
            (u64::from(y), i64::from(y as i32))
        };
        let t = u64::from(x) + yy + cin;
        let exact = i64::from(x as i32) + ey + cin as i64;
        let av = i32::try_from(exact).is_err();
        let r = if av && self.sat {
            if exact > 0 {
                0x7FFF_FFFF
            } else {
                0x8000_0000
            }
        } else {
            t as u32
        };
        self.fixed_result(n, r, t >> 32 != 0, av);
    }

    /// The fixed-point ALU opcodes of `Core::fixed_alu` that [`pe_supports`](super::pe_supports)
    /// lists.
    #[inline(always)]
    pub(super) fn fixed_alu(&mut self, op: u8, n: u8, rx: u32, ry: u32) {
        let plain = |s: &mut Self, r: u32| s.fixed_result(n, r, false, false);
        match op {
            0x01 => self.fixed_addsub(n, rx, ry, 0, false),
            0x02 => self.fixed_addsub(n, rx, ry, 1, true),
            0x22 => self.fixed_addsub(n, 0, rx, 1, true),
            0x29 => self.fixed_addsub(n, rx, 1, 0, false),
            0x21 => plain(self, rx),
            0x40 => plain(self, rx & ry),
            0x41 => plain(self, rx | ry),
            0x42 => plain(self, rx ^ ry),
            0x61 => plain(self, (rx as i32).min(ry as i32) as u32),
            0x62 => plain(self, (rx as i32).max(ry as i32) as u32),
            0x63 => {
                let lim = i64::from(ry as i32).abs();
                plain(self, i64::from(rx as i32).clamp(-lim, lim) as u32);
            }
            _ => {
                // 0x0A: signed compare; CACC shifts in `Rx > Ry`, no result register
                self.push_cacc((rx as i32) > (ry as i32));
                self.set_alu_flags((
                    rx == ry,
                    (rx as i32) < (ry as i32),
                    false,
                    false,
                    false,
                    false,
                ));
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::support::check_ops;
    use super::super::*;
    use super::*;
    use crate::core::aot_lower::LoweredOp;
    use crate::core::support::core_with;
    use crate::core::Core;

    #[test]
    fn fixed_ops_equal_the_interpreter_on_random_simd_state() {
        check_ops(Kern::Exact, 2_000, |op| {
            matches!(op, LoweredOp::Compute(ComputeOp::FixedAlu { .. }))
        });
    }

    #[test]
    fn a_saturating_add_clamps_and_flags_overflow() {
        let run = |sat: bool| {
            let mut c: Core = core_with(&[0x0001]);
            c.mode1 |= if sat { MODE1_ALUSAT } else { 0 };
            c.r[1] = 0x7FFF_FFFF;
            c.r[2] = 1;
            let mut pe = Pe::load(&mut c, false);
            pe.fixed_alu(0x01, 0, 0x7FFF_FFFF, 1);
            let st = pe.sticky();
            (c.r[0], c.flags.av, st & STKY_AOS != 0)
        };
        assert_eq!(run(true), (0x7FFF_FFFF, true, true), "ALUSAT clamps");
        assert_eq!(run(false), (0x8000_0000, true, true), "wraps without it");
    }
}
