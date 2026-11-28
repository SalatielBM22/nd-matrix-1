//! OWNER: W1-XALU. The flat dispatch table of the generic data-processing ids for the executor
//! loop (`exec/flat.rs`): one literal match arm per id `0..=95`, generated from
//! `k::dp(form, opcode, s) = form * 32 + opcode * 2 + s`.

/// One flat `match $u.kind` over every data-processing id (the executor loop, `exec/flat.rs`):
/// the 96 generic ids `0..=95` (`k::dp(form, opcode, s) = form * 32 + opcode * 2 + s`) call their
/// `dp::<OP, S, FORM>` arm directly, so a uop costs one jump-table dispatch instead of the family
/// lookup, the range test and the tuple decode of [`exec_dp`]. `$rest` adds the other arms of the
/// caller; the table is pinned to `k::dp` by `the_flat_table_calls_the_arm_of_its_own_id`.
macro_rules! flat_dp {
    ($u:ident, $r:expr, $f:expr, { $($rest:tt)* }) => {
        match $u.kind {
            0 => $crate::machine::sb::exec_alu::dp::<0, false, 0>($r, $f, $u),
            1 => $crate::machine::sb::exec_alu::dp::<0, true, 0>($r, $f, $u),
            2 => $crate::machine::sb::exec_alu::dp::<1, false, 0>($r, $f, $u),
            3 => $crate::machine::sb::exec_alu::dp::<1, true, 0>($r, $f, $u),
            4 => $crate::machine::sb::exec_alu::dp::<2, false, 0>($r, $f, $u),
            5 => $crate::machine::sb::exec_alu::dp::<2, true, 0>($r, $f, $u),
            6 => $crate::machine::sb::exec_alu::dp::<3, false, 0>($r, $f, $u),
            7 => $crate::machine::sb::exec_alu::dp::<3, true, 0>($r, $f, $u),
            8 => $crate::machine::sb::exec_alu::dp::<4, false, 0>($r, $f, $u),
            9 => $crate::machine::sb::exec_alu::dp::<4, true, 0>($r, $f, $u),
            10 => $crate::machine::sb::exec_alu::dp::<5, false, 0>($r, $f, $u),
            11 => $crate::machine::sb::exec_alu::dp::<5, true, 0>($r, $f, $u),
            12 => $crate::machine::sb::exec_alu::dp::<6, false, 0>($r, $f, $u),
            13 => $crate::machine::sb::exec_alu::dp::<6, true, 0>($r, $f, $u),
            14 => $crate::machine::sb::exec_alu::dp::<7, false, 0>($r, $f, $u),
            15 => $crate::machine::sb::exec_alu::dp::<7, true, 0>($r, $f, $u),
            16 => $crate::machine::sb::exec_alu::dp::<8, false, 0>($r, $f, $u),
            17 => $crate::machine::sb::exec_alu::dp::<8, true, 0>($r, $f, $u),
            18 => $crate::machine::sb::exec_alu::dp::<9, false, 0>($r, $f, $u),
            19 => $crate::machine::sb::exec_alu::dp::<9, true, 0>($r, $f, $u),
            20 => $crate::machine::sb::exec_alu::dp::<10, false, 0>($r, $f, $u),
            21 => $crate::machine::sb::exec_alu::dp::<10, true, 0>($r, $f, $u),
            22 => $crate::machine::sb::exec_alu::dp::<11, false, 0>($r, $f, $u),
            23 => $crate::machine::sb::exec_alu::dp::<11, true, 0>($r, $f, $u),
            24 => $crate::machine::sb::exec_alu::dp::<12, false, 0>($r, $f, $u),
            25 => $crate::machine::sb::exec_alu::dp::<12, true, 0>($r, $f, $u),
            26 => $crate::machine::sb::exec_alu::dp::<13, false, 0>($r, $f, $u),
            27 => $crate::machine::sb::exec_alu::dp::<13, true, 0>($r, $f, $u),
            28 => $crate::machine::sb::exec_alu::dp::<14, false, 0>($r, $f, $u),
            29 => $crate::machine::sb::exec_alu::dp::<14, true, 0>($r, $f, $u),
            30 => $crate::machine::sb::exec_alu::dp::<15, false, 0>($r, $f, $u),
            31 => $crate::machine::sb::exec_alu::dp::<15, true, 0>($r, $f, $u),
            32 => $crate::machine::sb::exec_alu::dp::<0, false, 1>($r, $f, $u),
            33 => $crate::machine::sb::exec_alu::dp::<0, true, 1>($r, $f, $u),
            34 => $crate::machine::sb::exec_alu::dp::<1, false, 1>($r, $f, $u),
            35 => $crate::machine::sb::exec_alu::dp::<1, true, 1>($r, $f, $u),
            36 => $crate::machine::sb::exec_alu::dp::<2, false, 1>($r, $f, $u),
            37 => $crate::machine::sb::exec_alu::dp::<2, true, 1>($r, $f, $u),
            38 => $crate::machine::sb::exec_alu::dp::<3, false, 1>($r, $f, $u),
            39 => $crate::machine::sb::exec_alu::dp::<3, true, 1>($r, $f, $u),
            40 => $crate::machine::sb::exec_alu::dp::<4, false, 1>($r, $f, $u),
            41 => $crate::machine::sb::exec_alu::dp::<4, true, 1>($r, $f, $u),
            42 => $crate::machine::sb::exec_alu::dp::<5, false, 1>($r, $f, $u),
            43 => $crate::machine::sb::exec_alu::dp::<5, true, 1>($r, $f, $u),
            44 => $crate::machine::sb::exec_alu::dp::<6, false, 1>($r, $f, $u),
            45 => $crate::machine::sb::exec_alu::dp::<6, true, 1>($r, $f, $u),
            46 => $crate::machine::sb::exec_alu::dp::<7, false, 1>($r, $f, $u),
            47 => $crate::machine::sb::exec_alu::dp::<7, true, 1>($r, $f, $u),
            48 => $crate::machine::sb::exec_alu::dp::<8, false, 1>($r, $f, $u),
            49 => $crate::machine::sb::exec_alu::dp::<8, true, 1>($r, $f, $u),
            50 => $crate::machine::sb::exec_alu::dp::<9, false, 1>($r, $f, $u),
            51 => $crate::machine::sb::exec_alu::dp::<9, true, 1>($r, $f, $u),
            52 => $crate::machine::sb::exec_alu::dp::<10, false, 1>($r, $f, $u),
            53 => $crate::machine::sb::exec_alu::dp::<10, true, 1>($r, $f, $u),
            54 => $crate::machine::sb::exec_alu::dp::<11, false, 1>($r, $f, $u),
            55 => $crate::machine::sb::exec_alu::dp::<11, true, 1>($r, $f, $u),
            56 => $crate::machine::sb::exec_alu::dp::<12, false, 1>($r, $f, $u),
            57 => $crate::machine::sb::exec_alu::dp::<12, true, 1>($r, $f, $u),
            58 => $crate::machine::sb::exec_alu::dp::<13, false, 1>($r, $f, $u),
            59 => $crate::machine::sb::exec_alu::dp::<13, true, 1>($r, $f, $u),
            60 => $crate::machine::sb::exec_alu::dp::<14, false, 1>($r, $f, $u),
            61 => $crate::machine::sb::exec_alu::dp::<14, true, 1>($r, $f, $u),
            62 => $crate::machine::sb::exec_alu::dp::<15, false, 1>($r, $f, $u),
            63 => $crate::machine::sb::exec_alu::dp::<15, true, 1>($r, $f, $u),
            64 => $crate::machine::sb::exec_alu::dp::<0, false, 2>($r, $f, $u),
            65 => $crate::machine::sb::exec_alu::dp::<0, true, 2>($r, $f, $u),
            66 => $crate::machine::sb::exec_alu::dp::<1, false, 2>($r, $f, $u),
            67 => $crate::machine::sb::exec_alu::dp::<1, true, 2>($r, $f, $u),
            68 => $crate::machine::sb::exec_alu::dp::<2, false, 2>($r, $f, $u),
            69 => $crate::machine::sb::exec_alu::dp::<2, true, 2>($r, $f, $u),
            70 => $crate::machine::sb::exec_alu::dp::<3, false, 2>($r, $f, $u),
            71 => $crate::machine::sb::exec_alu::dp::<3, true, 2>($r, $f, $u),
            72 => $crate::machine::sb::exec_alu::dp::<4, false, 2>($r, $f, $u),
            73 => $crate::machine::sb::exec_alu::dp::<4, true, 2>($r, $f, $u),
            74 => $crate::machine::sb::exec_alu::dp::<5, false, 2>($r, $f, $u),
            75 => $crate::machine::sb::exec_alu::dp::<5, true, 2>($r, $f, $u),
            76 => $crate::machine::sb::exec_alu::dp::<6, false, 2>($r, $f, $u),
            77 => $crate::machine::sb::exec_alu::dp::<6, true, 2>($r, $f, $u),
            78 => $crate::machine::sb::exec_alu::dp::<7, false, 2>($r, $f, $u),
            79 => $crate::machine::sb::exec_alu::dp::<7, true, 2>($r, $f, $u),
            80 => $crate::machine::sb::exec_alu::dp::<8, false, 2>($r, $f, $u),
            81 => $crate::machine::sb::exec_alu::dp::<8, true, 2>($r, $f, $u),
            82 => $crate::machine::sb::exec_alu::dp::<9, false, 2>($r, $f, $u),
            83 => $crate::machine::sb::exec_alu::dp::<9, true, 2>($r, $f, $u),
            84 => $crate::machine::sb::exec_alu::dp::<10, false, 2>($r, $f, $u),
            85 => $crate::machine::sb::exec_alu::dp::<10, true, 2>($r, $f, $u),
            86 => $crate::machine::sb::exec_alu::dp::<11, false, 2>($r, $f, $u),
            87 => $crate::machine::sb::exec_alu::dp::<11, true, 2>($r, $f, $u),
            88 => $crate::machine::sb::exec_alu::dp::<12, false, 2>($r, $f, $u),
            89 => $crate::machine::sb::exec_alu::dp::<12, true, 2>($r, $f, $u),
            90 => $crate::machine::sb::exec_alu::dp::<13, false, 2>($r, $f, $u),
            91 => $crate::machine::sb::exec_alu::dp::<13, true, 2>($r, $f, $u),
            92 => $crate::machine::sb::exec_alu::dp::<14, false, 2>($r, $f, $u),
            93 => $crate::machine::sb::exec_alu::dp::<14, true, 2>($r, $f, $u),
            94 => $crate::machine::sb::exec_alu::dp::<15, false, 2>($r, $f, $u),
            95 => $crate::machine::sb::exec_alu::dp::<15, true, 2>($r, $f, $u),
            $($rest)*
        }
    };
}
pub(in crate::machine::sb) use flat_dp;

#[cfg(test)]
mod tests {
    use crate::machine::sb::exec_alu::exec_dp;
    use crate::machine::sb::testkit::{edge_cpu, Rng};
    use crate::machine::sb::uop::{k, Uop};

    /// Run `u` through the flat table (with the other kinds unreachable) on `r` and `f`.
    fn flat(r: &mut [u32; 16], f: &mut u8, u: &Uop) {
        super::flat_dp!(u, r, f, { _ => unreachable!("not a generic id") })
    }

    #[test]
    fn the_flat_table_calls_the_arm_of_its_own_id() {
        let mut rng = Rng::new(0x7AB1E);
        for id in 0..96u8 {
            for case in 0..40u32 {
                let cpu = edge_cpu(&mut rng, 0x1000);
                let mut u = Uop::new(id, 0x1000);
                u.rd = rng.below(15) as u8;
                u.rn = rng.below(15) as u8;
                u.rm = rng.below(15) as u8;
                u.rs = rng.below(15) as u8;
                u.sh = rng.below(256) as u8 & if id >= 64 { 0xE0 } else { 0xFF };
                u.imm = rng.biased();
                let (mut ra, mut rb) = (cpu.r, cpu.r);
                let (mut fa, mut fb) = ((case % 16) as u8, (case % 16) as u8);
                exec_dp(&mut ra, &mut fa, &u);
                flat(&mut rb, &mut fb, &u);
                assert_eq!(
                    (ra, fa),
                    (rb, fb),
                    "id {id} ({})",
                    k::dp(id as u32 / 32, id as u32 / 2 % 16, id & 1 != 0)
                );
            }
        }
    }
}
