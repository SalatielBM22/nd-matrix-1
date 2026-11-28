//! OWNER: W1-XALU. Executor arms of the data-processing uops, tier 2 (safe Rust).
//!
//! Spec (design note 3.1 and 4.3, WP W1-XALU): [`exec_dp`] runs one uop of kind `0..=111` on the
//! register file `r` and the flag nibble `f` (`n << 3 | z << 2 | c << 1 | v`, I4); `cpu` is not
//! touched, the executor loop unpacks `f` at every exit. Semantics are those of `Cpu::dp_exec`:
//!
//! * generic ids `0..=95` (`k::dp(form, opcode, s)`) run through one arm per `(OP, S, FORM)`
//!   const-generic combination; the shifter is `alu::shift` (form 1: `sh = type << 5 | amount`,
//!   LSR/ASR #0 = 32 and ROR #0 = RRX resolved by `imm = true`; form 2: `sh = type << 5`, amount
//!   from the low byte of `r[rs]`; form 0: `imm` is the rotated immediate, `sh` bit 0 set when the
//!   rotation was 0 so the shifter carry is C, else bit 31 of `imm`);
//! * arithmetic goes through `alu::add_c` (`sub`/`cmp` = `a + !b + 1`, `rsb` = `b + !a + 1`,
//!   `adc`/`sbc`/`rsc` use the pre-instruction C), logic ops take the shifter carry and keep V,
//!   test ops (`tst teq cmp cmn`) write no register, flags are written only when S;
//! * the specialised ids `96..=107` are the generic id they replace without the shifter: `MOV_REG`
//!   reads `rm`, `MOV_IMM`/`MVN_IMM` read `imm`, `ADD_IMM`/`SUB_IMM`/`ORR_IMM` read `rn` and `imm`,
//!   `ADD_REG`/`SUB_REG` read `rn` and `rm` (lsl #0), the compares and tests (always S) read `rn`
//!   and `imm` or `rm`; `TST_IMM` follows the form-0 `sh` bit 0 convention, `TST_REG` leaves C;
//! * the multiply ids `108..=111` (`k::mul(acc, s)` = `MUL + acc * 2 + s`, WP W2-MUL) run
//!   [`exec_mul_with`] (child module `mul`): `rd = rm * rs (+ rn)` modulo 2^32, N and Z from the
//!   result when S, C and V untouched (the `0 | 1` case of `Cpu::arm_mul`). The lowerer
//!   (`lower_mul.rs`) stores the destination in `rd` (instruction bits 19..16), the accumulator
//!   in `rn` (15..12, 0 for `MUL`), `rs` (11..8) and `rm` (3..0).
//! * `r15` is never read or written (I2): every register field is `0..=14` (`debug_assert!`).
//!
//! Registered statically in `exec::run_sb` (family `k::Family::Dp`). The signature is frozen.
//!
//! Provenance: VERIFIED equal to `Cpu::dp_exec` / `Cpu::arm_mul` (the interpreter, the exactness
//! oracle of the design) by `diff::*`, `kill::*` and `mul::tests::*`: 2,000 random states per
//! `(op, S, form)`, every opcode on 13 x 13 edge operand pairs x 16 flag nibbles, the shifter on
//! every type x amount (and 17 register amounts) x 13 values x 16 nibbles, the 12 specialised ids
//! against the interpreter and their generic id; zero differences. `spec.rs` holds expectations
//! written from the ARM architecture rules, independent of the interpreter. That the interpreter
//! itself matches the AM1705 core stays ASSUMED, as in `cpu/`.
//!
//! Mutation sites (layer L5, `cfg(test)` only): ids `300..=349` are this file's (W1-XMEM takes
//! `350..=399` of the block shared by the two packages; 317 is the multiply dispatch of W2-MUL); `MUTANTS` lists them for W3-VERIF, and
//! `kill.rs` proves each one is killed by this file's differential suite.

use super::uop::{k, Uop};
use crate::cpu::alu::{add_c, shift};

mod mul;
mod special;
pub(super) mod table;
pub(super) use mul::exec_mul_flat;
pub use mul::{exec_mul, exec_mul_with};
pub(super) use special::{
    add_imm, add_reg, cmp_imm, cmp_reg, mov_imm, mov_reg, mvn_imm, orr_imm, sub_imm, sub_reg,
    tst_imm, tst_reg,
};

#[cfg(test)]
mod diff;
#[cfg(test)]
mod kill;
#[cfg(test)]
mod spec;

type Regs = [u32; 16];

/// L5 mutation site: true only inside `mutants::with(id, ..)` of a test build.
#[cfg(test)]
#[inline(always)]
fn mutant(id: u32) -> bool {
    super::mutants::is_active(id)
}

#[cfg(not(test))]
#[inline(always)]
const fn mutant(_id: u32) -> bool {
    false
}

/// `(id, name)` of the mutants planted in `exec_alu.rs` and `exec_alu/mul.rs`.
#[cfg(test)]
pub(crate) const MUTANTS: &[(u32, &str)] = &[
    (300, "adc_ignores_carry_in"),
    (301, "sbc_inverts_carry_in"),
    (302, "rsb_operands_not_swapped"),
    (303, "logic_ops_clear_v"),
    (304, "immediate_rot0_carry_from_bit31"),
    (305, "register_shift_amount_5_bits"),
    (306, "lsr_asr_imm0_is_no_shift"),
    (307, "test_ops_write_back"),
    (308, "cmp_special_carry_inverted"),
    (309, "flags_written_without_s"),
    (310, "rrx_carry_in_is_zero"),
    (311, "cmp_imm_adds"),
    (312, "mvn_imm_not_inverted"),
    (313, "tst_reg_clears_c"),
    (314, "mla_drops_accumulator"),
    (315, "muls_flags_not_written"),
    (316, "mul_with_swaps_acc_and_s"),
    (317, "mul_id_dispatch_ignores_the_acc_bit"),
];

/// Register `i` (`0..=14`).
#[inline(always)]
fn reg(r: &Regs, i: u8) -> u32 {
    debug_assert!(i < 15, "I2: a data-processing uop never names r15 ({i})");
    r[(i & 15) as usize]
}

/// Write register `i` (`0..=14`).
#[inline(always)]
fn put(r: &mut Regs, i: u8, v: u32) {
    debug_assert!(i < 15, "I2: a data-processing uop never names r15 ({i})");
    r[(i & 15) as usize] = v;
}

/// N and Z of `res` in nibble position.
#[inline(always)]
const fn nz(res: u32) -> u8 {
    (((res >> 31) as u8) << 3) | (((res == 0) as u8) << 2)
}

/// Whole nibble of an arithmetic result.
#[inline(always)]
const fn nzcv(res: u32, carry: bool, ovf: bool) -> u8 {
    nz(res) | ((carry as u8) << 1) | ovf as u8
}

/// `a - b` with carry "no borrow" and signed overflow; equal to `add_c(a, !b, true)` (checked by
/// `sub_c_equals_add_c_of_the_complement`) without the 64-bit widening.
#[inline(always)]
fn sub_c(a: u32, b: u32) -> (u32, bool, bool) {
    let (res, borrow) = a.overflowing_sub(b);
    (res, !borrow, (a as i32).overflowing_sub(b as i32).1)
}

/// `a + b` with carry-out and signed overflow; equal to `add_c(a, b, false)`.
#[inline(always)]
fn add_nc(a: u32, b: u32) -> (u32, bool, bool) {
    let (res, carry) = a.overflowing_add(b);
    (res, carry, (a as i32).overflowing_add(b as i32).1)
}

/// Nibble of `a - b` (a compare): carry is "no borrow".
#[inline(always)]
fn sub_flags(a: u32, b: u32) -> u8 {
    let (res, carry, ovf) = sub_c(a, b);
    nzcv(res, carry != mutant(308), ovf)
}

/// Second operand and shifter carry of operand form `FORM`; `c` is the pre-instruction C.
#[inline(always)]
fn operand<const FORM: u32>(r: &Regs, u: &Uop, c: bool) -> (u32, bool) {
    let ty = (u.sh >> 5 & 3) as u32;
    match FORM {
        0 => {
            let rot0 = u.sh & 1 != 0 && !mutant(304);
            (u.imm, if rot0 { c } else { u.imm >> 31 != 0 })
        }
        1 => {
            let amount = (u.sh & 31) as u32;
            if mutant(306) && amount == 0 && ty != 0 && ty != 3 {
                return (reg(r, u.rm), c);
            }
            shift(ty, amount, reg(r, u.rm), c && !mutant(310), true)
        }
        _ => {
            let amount = reg(r, u.rs) & if mutant(305) { 31 } else { u32::MAX };
            shift(ty, amount, reg(r, u.rm), c, false)
        }
    }
}

/// One generic data-processing arm: opcode `OP`, S bit `S`, operand form `FORM`.
#[inline(always)]
pub(super) fn dp<const OP: u32, const S: bool, const FORM: u32>(r: &mut Regs, f: &mut u8, u: &Uop) {
    let fl = *f;
    let (c, v) = (fl & 2 != 0, fl & 1 != 0 && !mutant(303));
    let (b, sc) = operand::<FORM>(r, u, c);
    let a = if matches!(OP, 13 | 15) {
        0
    } else {
        reg(r, u.rn)
    };
    // (result, carry, overflow): logic ops pass the shifter carry and the old V through
    let (res, carry, ovf) = match OP {
        0 | 8 => (a & b, sc, v),
        1 | 9 => (a ^ b, sc, v),
        2 | 10 => sub_c(a, b),
        3 if mutant(302) => sub_c(a, b),
        3 => sub_c(b, a),
        4 | 11 => add_nc(a, b),
        5 => add_c(a, b, c && !mutant(300)),
        6 => add_c(a, !b, c != mutant(301)),
        7 => add_c(b, !a, c),
        12 => (a | b, sc, v),
        13 => (b, sc, v),
        14 => (a & !b, sc, v),
        _ => (!b, sc, v),
    };
    if S || mutant(309) {
        *f = nzcv(res, carry, ovf);
    }
    if !matches!(OP, 8..=11) || mutant(307) {
        put(r, u.rd, res);
    }
}

/// Expand the 96 generic ids into `dp::<OP, S, FORM>` calls, keyed by `(form, opcode, s)`.
macro_rules! generic_arms {
    ($r:ident, $f:ident, $u:ident; $($op:literal)*) => {
        match (($u.kind >> 5) as u32, ($u.kind >> 1 & 15) as u32, $u.kind & 1 != 0) {
            $((0, $op, false) => dp::<$op, false, 0>($r, $f, $u),
              (0, $op, true) => dp::<$op, true, 0>($r, $f, $u),)*
            $((1, $op, false) => dp::<$op, false, 1>($r, $f, $u),
              (1, $op, true) => dp::<$op, true, 1>($r, $f, $u),)*
            $((2, $op, false) => dp::<$op, false, 2>($r, $f, $u),
              (2, $op, true) => dp::<$op, true, 2>($r, $f, $u),)*
            _ => unreachable!("generic data-processing id {} out of range", $u.kind),
        }
    };
}

/// The specialised ids `MOV_IMM..=ORR_IMM`: no shifter, no generic operand decoding.
#[inline(always)]
fn special(r: &mut Regs, f: &mut u8, u: &Uop) {
    match u.kind {
        k::MOV_IMM => mov_imm(r, u),
        k::MOV_REG => mov_reg(r, u),
        k::MVN_IMM => mvn_imm(r, u),
        k::ADD_IMM => add_imm(r, u),
        k::SUB_IMM => sub_imm(r, u),
        k::ADD_REG => add_reg(r, u),
        k::SUB_REG => sub_reg(r, u),
        k::ORR_IMM => orr_imm(r, u),
        k::CMP_IMM => cmp_imm(r, f, u),
        k::CMP_REG => cmp_reg(r, f, u),
        k::TST_IMM => tst_imm(r, f, u),
        k::TST_REG => tst_reg(r, f, u),
        kind => unreachable!("kind {kind} is not a specialised data-processing id"),
    }
}

/// Execute one data-processing uop (kind `0..=107`) on the registers `r` and the flag nibble
/// `f`. Any other kind is a bug of the caller (`k::family`), not a guest condition.
#[inline]
pub fn exec_dp(r: &mut [u32; 16], f: &mut u8, u: &Uop) {
    match u.kind {
        0..=95 => generic_arms!(r, f, u; 0 1 2 3 4 5 6 7 8 9 10 11 12 13 14 15),
        96..=107 => special(r, f, u),
        k::MUL..=k::MLAS => exec_mul_flat(r, f, u, u.kind - k::MUL),
        kind => unreachable!(
            "uop kind {kind} is not a data-processing uop (family {:?})",
            k::family(kind)
        ),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_data_processing_id_has_an_arm_and_nothing_else_does() {
        let mut ran = 0;
        for kind in 0..=255u8 {
            if k::family(kind) == k::Family::Dp {
                let (mut r, mut f) = ([0u32; 16], 0u8);
                exec_dp(&mut r, &mut f, &Uop::new(kind, 0x1000));
                ran += 1;
            }
        }
        assert_eq!(
            ran, 112,
            "96 generic ids + 12 specialised ids + 4 multiplies"
        );
        for kind in [112u8, 128, 129, 144, 160, 255] {
            let caught = std::panic::catch_unwind(|| {
                exec_dp(&mut [0; 16], &mut 0, &Uop::new(kind, 0x1000));
            });
            assert!(caught.is_err(), "kind {kind} is not a data-processing id");
        }
    }

    #[test]
    fn sub_c_equals_add_c_of_the_complement() {
        const EDGES: [u32; 9] = [
            0,
            1,
            2,
            0x7FFF_FFFE,
            0x7FFF_FFFF,
            0x8000_0000,
            0x8000_0001,
            0xFFFF_FFFE,
            0xFFFF_FFFF,
        ];
        for a in EDGES {
            for b in EDGES {
                assert_eq!(sub_c(a, b), add_c(a, !b, true), "{a:#x} - {b:#x}");
                assert_eq!(add_nc(a, b), add_c(a, b, false), "{a:#x} + {b:#x}");
            }
        }
    }

    #[test]
    fn the_nibble_helpers_pack_n_z_c_v_in_the_cpu_layout() {
        assert_eq!(nz(0), 4);
        assert_eq!(nz(0x8000_0000), 8);
        assert_eq!(nz(1), 0);
        assert_eq!(nzcv(0x8000_0000, true, true), 8 | 2 | 1);
        // the layout of `uop::pack_flags` (`Cpu::nzcv`)
        let mut c = crate::cpu::Cpu::new();
        c.n = true;
        c.c = true;
        assert_eq!(crate::machine::sb::uop::pack_flags(&c), 8 | 2);
    }
}
