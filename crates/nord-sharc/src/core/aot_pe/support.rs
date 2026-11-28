//! Test fixture of the `aot_pe` submodules: random lowered ops run on the interpreter and on a
//! [`Pe`] from identical random SIMD states, compared field by field.
use super::super::aot_lower::LoweredOp;
use super::super::support::core_with;
use super::*;

pub(super) fn run_pe(core: &mut Core, ops: &[LoweredOp], kern: Kern) {
    for y in [false, true] {
        let mut pe = Pe::load(core, y).with_kern(kern);
        for &op in ops {
            match op {
                LoweredOp::Compute(c) => pe.exec(c),
                LoweredOp::LoadImm { reg, value } => pe.load_imm(reg, value),
                LoweredOp::RegMove { src, dst, compute } => {
                    let m = pe.move_src(src);
                    if let Some(c) = compute {
                        pe.exec(c);
                    }
                    pe.move_dst(dst, m);
                }
                LoweredOp::Shift { op, n, x, ry } => pe.shift(op, n, x, ry),
            }
        }
        let st = pe.sticky();
        core.aot_pe_end(y, st);
    }
}

struct Rng(u64);
impl Rng {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }
    fn reg(&mut self) -> u8 {
        (self.next() % 6) as u8 + 8 // few registers, in the multifunction x/y ranges, to force hazards
    }
    fn float(&mut self) -> u32 {
        let v = self.next();
        match v % 12 {
            0 => 0,
            1 => 0x7F80_0000 | (v >> 40) as u32 & 0x8000_0000,
            2 => (v >> 8) as u32 & 0x807F_FFFF,
            3 => 0x7FFF_FFFF,
            4 => (v >> 8) as u32,
            _ => ((v >> 8) as u32 & 0x807F_FFFF) | ((120 + (v >> 50) as u32 % 14) << 23),
        }
    }
}

/// A copy of the state the ops touch (registers, floats extensions, flags, ASTAT, STKY, mode).
fn clone_state(c: &Core) -> Core {
    let mut n = core_with(&[0x0001]);
    n.mode1 = c.mode1;
    n.r = c.r;
    n.s = c.s;
    n.flags = c.flags;
    n.flags_y = c.flags_y;
    n.sys.astat_extra = c.sys.astat_extra;
    n.sys.stky = c.sys.stky;
    n.fx = c.fx;
    n.fx_y = c.fx_y;
    n
}

fn random_op(r: &mut Rng) -> LoweredOp {
    let (n, x, y) = (r.reg() % 8, r.reg(), r.reg() + 4);
    let (n, x, y) = (n, x.min(15), y.min(15));
    let falu = |op| ComputeOp::FloatAlu { op, n, x, y };
    let ops = [
        0x81, 0x82, 0xDA, 0xE0, 0xE1, 0xE2, 0xE3, 0xA2, 0xC4, 0x89, 0x8A, 0xA1, 0xB0, 0xC5, 0xC9,
        0xD9,
    ];
    match r.next() % 14 {
        12 | 13 => LoweredOp::Compute(ComputeOp::Shifter {
            op: [
                0x00, 0x04, 0x08, 0x20, 0x24, 0x40, 0x44, 0x48, 0x4C, 0x64, 0x6C, 0xC0, 0xC4, 0xC8,
                0xCC,
            ][(r.next() % 15) as usize],
            n,
            x,
            y,
        }),
        0..=3 => LoweredOp::Compute(falu(ops[(r.next() % 16) as usize])),
        4 | 5 => LoweredOp::Compute(ComputeOp::FloatMul { n, x, y }),
        6 => LoweredOp::Compute(ComputeOp::FixedAlu {
            op: [
                0x01, 0x02, 0x0A, 0x21, 0x22, 0x29, 0x40, 0x41, 0x42, 0x61, 0x62, 0x63,
            ][(r.next() % 12) as usize],
            n,
            x,
            y,
        }),
        7 => {
            let c = (1u64 << 22)
                | (3 << 19)
                | ((r.next() % 8) << 16)
                | (u64::from(n) << 12)
                | (u64::from(n.wrapping_add(1) & 15) << 8)
                | ((r.next() % 4) << 6)
                | ((r.next() % 4) << 4)
                | ((r.next() % 4) << 2)
                | (r.next() % 4);
            LoweredOp::Compute(ComputeOp::Multifunction { c })
        }
        8 => LoweredOp::LoadImm {
            reg: n,
            value: r.float(),
        },
        9 => LoweredOp::RegMove {
            src: x,
            dst: n,
            compute: (r.next() & 1 == 0).then(|| falu(0x82)),
        },
        _ => LoweredOp::Shift {
            op: [
                0xC0, 0xC4, 0xC8, 0x00, 0x04, 0x08, 0x20, 0x24, 0x40, 0x44, 0x48, 0x4C, 0x64, 0x6C,
                0xCC,
            ][(r.next() % 15) as usize],
            n,
            x,
            ry: if r.next() & 1 == 0 {
                (r.next() % 40) as u32
            } else {
                r.next() as u32 >> (r.next() % 20)
            },
        },
    }
}

/// Runs random sequences of the ops `keep` accepts (and [`pe_supports`]) on the interpreter and
/// on a [`Pe`] with the tier `kern` and compares the whole state; at least `min_ops` ops must
/// have been checked.
pub(super) fn check_ops(kern: Kern, min_ops: usize, keep: impl Fn(&LoweredOp) -> bool) {
    let mut r = Rng(0x9E37_79B9_7F4A_7C15);
    let mut tested = 0;
    for case in 0..6000 {
        let ops: Vec<LoweredOp> = (0..12)
            .map(|_| random_op(&mut r))
            .filter(|op| keep(op))
            .filter(|op| match op {
                LoweredOp::Compute(c) => pe_supports(*c),
                LoweredOp::RegMove { compute, .. } => compute.is_none_or(pe_supports),
                LoweredOp::Shift { op, .. } => pe_supports_shift(*op),
                LoweredOp::LoadImm { .. } => true,
            })
            .collect();
        let mut a = core_with(&[0x0001]);
        let mut b = core_with(&[0x0001]);
        for c in [&mut a, &mut b] {
            c.mode1 = (1 << 21) | [0, 1 << 15, 1 << 16, 1 << 13, 1 << 31][case % 5];
        }
        for k in 0..16 {
            let (x, y) = (r.float(), r.float());
            (a.r[k], b.r[k]) = (x, x);
            (a.s[k], b.s[k]) = (y, y);
        }
        let flags = r.next();
        for c in [&mut a, &mut b] {
            c.flags.ac = flags & 1 == 1;
            c.flags_y.az = flags & 2 != 0;
            c.sys.astat_extra = [(flags >> 8) as u32 & 0x4FF, (flags >> 24) as u32 & 0x4FF];
        }
        let (a0, b0) = (clone_state(&a), clone_state(&b));
        a.run_lowered(&ops);
        run_pe(&mut b, &ops, kern);
        if let Some(m) = a.state_mismatch(&b) {
            // report the shortest failing prefix of the sequence
            for k in 1..=ops.len() {
                let (mut pa, mut pb) = (clone_state(&a0), clone_state(&b0));
                pa.run_lowered(&ops[..k]);
                run_pe(&mut pb, &ops[..k], kern);
                if let Some(mk) = pa.state_mismatch(&pb) {
                    panic!(
                        "case {case}: first failing op {:?} (after {k}): {mk}",
                        ops[k - 1]
                    );
                }
            }
            panic!("case {case}: {m}");
        }
        tested += ops.len();
    }
    assert!(tested > min_ops, "{tested}");
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pe_ops_equal_interpreter_ops_on_random_simd_state() {
        check_ops(Kern::Exact, 40_000, |_| true);
    }

    #[test]
    fn guarded_pe_ops_equal_interpreter_ops_on_random_simd_state() {
        check_ops(Kern::Guarded, 40_000, |_| true);
    }

    #[test]
    fn the_generator_is_deterministic_and_stays_in_the_register_ranges() {
        let (mut a, mut b) = (Rng(1), Rng(1));
        for _ in 0..100 {
            let (x, y) = (random_op(&mut a), random_op(&mut b));
            assert_eq!(x, y);
        }
        let mut r = Rng(7);
        assert!((0..100).all(|_| (8..14).contains(&r.reg())));
    }
}
