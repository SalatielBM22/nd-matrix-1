//! OWNER: W2-XCORE (profile-driven). Direct arms for the instruction classes that the dynamic
//! profile of a real boot slice (`arm-sb-prof`, `docs/specs/arm0-superblocks.md` section 13) shows
//! running as `GENERIC` / `GENERIC_END` uops: the long multiplies `UMULL UMLAL SMULL SMLAL`, `CLZ`,
//! `ldm {.., pc}` (a function return) and the conditional `bl`.
//!
//! Each arm is the interpreter's handler (`Cpu::arm_mul`, `arm_misc`, `arm_ldm`, `h_bl`) restated
//! on the registers and the flag nibble, for the encodings it can state exactly: a word it does
//! not recognise, a `pc` operand, `cond == 0xF` or an `S` bit it does not model returns `false`
//! and the caller runs the interpreter as before (I8). The interpreter costs about 190 to 270
//! host instructions for these words (it walks all 16 register-list bits, decodes the word again
//! and goes through the handler table); the arms cost 30 to 80.
//!
//! Exactness: `fast_arms_equal_the_interpreter` runs every class against `Cpu::step` through the
//! lowering (`testgen::lowered_vs_step`: registers, flags, ordered bus log, `bus.pc`, the fault),
//! on random and edge states, with every condition and every flag nibble; the mutation sites
//! `670..=684` are killed by it (`fast_arms_kill_every_mutant`).
//!
//! Provenance: the arms are VERIFIED equal to `Cpu::step` (the oracle of the tier design) by the
//! suites named above; the class masks and the arms are therefore tagged ASSUMED with respect to
//! the AM1705 core, as everything that rests on the interpreter in `cpu/`.

use super::mutant;
use crate::cpu::Cpu;
use crate::machine::sb::bus::SbBus;
use crate::machine::sb::uop::{holds, Uop};

/// `(id, name)` of the mutation sites of this file (block `670..=699`, additive).
#[cfg(test)]
pub(crate) const FAST_MUTANTS: &[(u32, &str)] = &[
    (670, "fast long mul: always unsigned"),
    (671, "fast long mul: the accumulate bit is ignored"),
    (672, "fast long mul: N from the low word"),
    (
        673,
        "fast long mul: the high word is written before the low word",
    ),
    (674, "fast clz: counts trailing zeros"),
    (675, "fast ldm pc: the write-back is skipped"),
    (
        676,
        "fast ldm pc: written back although the base is in the list",
    ),
    (677, "fast ldm pc: the condition is ignored"),
    (678, "fast ldm pc: the pc load does not interwork"),
    (679, "fast ldm pc: decrement-before starts one word low"),
    (680, "fast ldm pc: the pc is the lowest word of the block"),
    (681, "fast bl: the link register is not written"),
    (682, "fast bl: the condition is ignored"),
    (
        683,
        "fast bl: a failed condition leaves the pc on the instruction",
    ),
    (684, "fast long mul: the condition is ignored"),
];

/// ASSUMED (equal to the interpreter, not shown equal to the AM1705 core): `UMULL UMLAL SMULL SMLAL` (`cond 0000 1UAS`, bits 7..4 = 1001; opcode field 4..=7) as
/// `(mask, value)` = the class `Cpu::arm_mul` runs as a long multiply, checked by
/// `fast_arms_equal_the_interpreter`, zero differences over 750 words on random and edge states.
const LONG_MUL: (u32, u32) = (0x0F80_00F0, 0x0080_0090);
/// ASSUMED (as above): `clz{cond} rd, rm` (`0001 0110 1111 rd 1111 0001 rm`) = the `(11, 1)` case of
/// `Cpu::arm_misc`, same check; the SBO fields must be exactly 1.
const CLZ: (u32, u32) = (0x0FFF_0FF0, 0x016F_0F10);
/// ASSUMED (as above): `ldm{cond}{mode} rn{!}, {.., pc}` without the S bit (`100`, S = 0, L = 1, bit 15 = 1)
/// = the pc-in-list case of `Cpu::arm_ldm`, same check.
const LDM_PC: (u32, u32) = (0x0E50_8000, 0x0810_8000);
/// ASSUMED (as above): `bl{cond}` (`1011`) = `h_bl`, same check (`cond == 0xF` is `blx`, excluded).
const BL: (u32, u32) = (0x0F00_0000, 0x0B00_0000);

/// True when `word` is in the class `(mask, value)`.
#[inline(always)]
const fn is(word: u32, (mask, value): (u32, u32)) -> bool {
    word & mask == value
}

/// Condition of `word` against the nibble; `cond == 0xF` is the unconditional space (a different
/// instruction set), which no arm here takes.
#[inline(always)]
fn cond_holds(word: u32, f: u8) -> bool {
    holds((word >> 28) as u8, f)
}

/// Registers `0..=14` only: a `pc` operand reads `pc + 8`, which only the interpreter reproduces.
#[inline(always)]
fn no_pc(regs: [u32; 4]) -> bool {
    regs.iter().all(|r| *r != 15)
}

/// A non-ender `GENERIC` word as an arm: `UMULL UMLAL SMULL SMLAL` (with `S`).
/// `true` when the word was executed here (the nibble `f` updated), `false` for the interpreter.
#[inline]
pub(in crate::machine::sb) fn pure(r: &mut [u32; 16], f: &mut u8, word: u32) -> bool {
    if word >> 28 == 15 {
        return false;
    }
    if is(word, LONG_MUL) {
        let (hi, lo) = ((word >> 16 & 15) as usize, (word >> 12 & 15) as usize);
        let (rs, rm) = ((word >> 8 & 15) as usize, (word & 15) as usize);
        if !no_pc([hi as u32, lo as u32, rs as u32, rm as u32]) {
            return false;
        }
        if cond_holds(word, *f) || mutant(684) {
            long_mul(r, f, word, (hi, lo, rs, rm));
        }
        return true;
    }
    false
}

/// `Cpu::arm_mul`, opcode field 4..=7: a 64-bit product, optionally accumulated into `hi:lo`, the
/// low word written first, N and Z from the 64-bit result when S (C and V unchanged).
#[inline(always)]
fn long_mul(
    r: &mut [u32; 16],
    f: &mut u8,
    word: u32,
    (hi, lo, rs, rm): (usize, usize, usize, usize),
) {
    let (rs_v, rm_v) = (r[rs], r[rm]);
    let signed = word >> 22 & 1 != 0 && !mutant(670);
    let accumulate = word >> 21 & 1 != 0 && !mutant(671);
    let prod = if signed {
        (rm_v as i32 as i64).wrapping_mul(rs_v as i32 as i64) as u64
    } else {
        u64::from(rm_v) * u64::from(rs_v)
    };
    let acc = if accumulate {
        u64::from(r[hi]) << 32 | u64::from(r[lo])
    } else {
        0
    };
    let v = prod.wrapping_add(acc);
    if mutant(673) {
        r[hi] = (v >> 32) as u32;
        r[lo] = v as u32;
    } else {
        r[lo] = v as u32;
        r[hi] = (v >> 32) as u32;
    }
    if word >> 20 & 1 != 0 {
        let n = if mutant(672) { v >> 31 } else { v >> 63 } & 1;
        *f = (*f & 3) | (n as u8) << 3 | ((v == 0) as u8) << 2;
    }
}

/// A `GENERIC_END` word as an arm: `ldm{cond} rn{!}, {.., pc}` (no `S`), `bl{cond}` and `clz{cond}`
/// (the predecoder classes it `SLOW`, and every `SLOW` word ends a block). The arm
/// leaves `cpu.r[15]` and `cpu.thumb` as the interpreter does; the caller leaves through the
/// `Dynamic` exit. `true` when executed here, `false` for the interpreter.
#[inline]
pub(in crate::machine::sb) fn ender<B: SbBus>(cpu: &mut Cpu, bus: &mut B, f: u8, u: &Uop) -> bool {
    let word = u.imm;
    if word >> 28 == 15 {
        return false;
    }
    if is(word, LDM_PC) && word >> 16 & 15 != 15 {
        ldm_pc(cpu, bus, f, word, u.pc);
        return true;
    }
    if is(word, BL) {
        bl(cpu, f, word, u.pc);
        return true;
    }
    if is(word, CLZ) {
        let (rd, rm) = ((word >> 12 & 15) as usize, (word & 15) as usize);
        if no_pc([rd as u32, rm as u32, 0, 0]) {
            cpu.jumped = false;
            if cond_holds(word, f) {
                cpu.r[rd] = if mutant(674) {
                    cpu.r[rm].trailing_zeros()
                } else {
                    cpu.r[rm].leading_zeros()
                };
            }
            cpu.r[15] = u.pc.wrapping_add(if cpu.thumb { 2 } else { 4 });
            return true;
        }
    }
    false
}

/// `exec_decoded` around `arm_ldm` for a load with `pc` in the list: the base is read once, the
/// block is read from the lowest address upwards, the base is written back unless it is in the
/// list, then `branch(pc_value, interwork)`.
#[inline(always)]
fn ldm_pc<B: SbBus>(cpu: &mut Cpu, bus: &mut B, f: u8, word: u32, pc: u32) {
    cpu.jumped = false;
    if !(cond_holds(word, f) || mutant(677)) {
        cpu.r[15] = pc.wrapping_add(if cpu.thumb { 2 } else { 4 });
        return;
    }
    let (p, up, wb) = (
        word >> 24 & 1 != 0,
        word >> 23 & 1 != 0,
        word >> 21 & 1 != 0,
    );
    let rn = (word >> 16 & 15) as usize;
    let list = word & 0xFFFF;
    let n = list.count_ones();
    let base = cpu.r[rn];
    let low = match (up, p) {
        (true, false) => base,
        (true, true) => base.wrapping_add(4),
        (false, false) => base.wrapping_sub(4 * n).wrapping_add(4),
        (false, true) if mutant(679) => base.wrapping_sub(4 * n).wrapping_sub(4),
        (false, true) => base.wrapping_sub(4 * n),
    };
    let wb_val = if up {
        base.wrapping_add(4 * n)
    } else {
        base.wrapping_sub(4 * n)
    };
    let (mut addr, mut rest, mut pc_val) = (low, list, 0u32);
    while rest != 0 {
        let i = rest.trailing_zeros() as usize;
        rest &= rest - 1;
        let v = bus.read32(addr & !3);
        addr = addr.wrapping_add(4);
        if i == 15 {
            pc_val = if mutant(680) { cpu.r[0] } else { v };
        } else {
            cpu.r[i] = v;
        }
    }
    if wb && !mutant(675) && (list >> rn & 1 == 0 || mutant(676)) {
        cpu.r[rn] = wb_val;
    }
    cpu.branch(pc_val, !mutant(678));
}

/// `exec_decoded` around `h_bl`: `r14 = pc + 4`, `branch(pc + 8 + offset, no interwork)` when
/// the condition holds, else the next word.
#[inline(always)]
fn bl(cpu: &mut Cpu, f: u8, word: u32, pc: u32) {
    cpu.jumped = false;
    if !(cond_holds(word, f) || mutant(682)) {
        let next = if mutant(683) { pc } else { pc.wrapping_add(4) };
        cpu.r[15] = next;
        return;
    }
    let off = (((word & 0x00FF_FFFF) << 8) as i32 >> 6) as u32;
    if !mutant(681) {
        cpu.r[14] = pc.wrapping_add(4);
    }
    cpu.branch(pc.wrapping_add(8).wrapping_add(off), false);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::sb::testgen::lowered_vs_step;
    use crate::machine::sb::testkit::{edge_cpu, random_cpu, Rng};

    /// A random word of one class (`mask` bits fixed to `fixed`), any condition but `0xF`, and no
    /// `pc` in the 4-bit register fields at the bit positions `regs` (so the arm, not the
    /// interpreter fallback, runs).
    fn word(rng: &mut Rng, (mask, fixed): (u32, u32), regs: &[u32]) -> u32 {
        let mut w = (rng.next() & !mask) | fixed;
        w = (w & 0x0FFF_FFFF) | (rng.below(15) << 28);
        for at in regs {
            while w >> at & 15 == 15 {
                w = (w & !(15 << at)) | (rng.below(15) << at);
            }
        }
        w
    }

    /// Every class on random and edge states: the interpreter is the oracle.
    pub(in crate::machine::sb) fn run_all() {
        let mut rng = Rng::new(0xFA57_0001);
        let classes: [((u32, u32), &[u32]); 4] = [
            (LONG_MUL, &[16, 12, 8, 0]),
            (CLZ, &[12, 0]),
            (LDM_PC, &[16]),
            (BL, &[]),
        ];
        for i in 0..3000u64 {
            let pc = 0x1000 + 4 * rng.below(0x400);
            let cpu = if i % 2 == 0 {
                random_cpu(&mut rng, pc)
            } else {
                edge_cpu(&mut rng, pc)
            };
            let (class, regs) = classes[i as usize % 4];
            let w = word(&mut rng, class, regs);
            lowered_vs_step(w, &cpu, i).unwrap_or_else(|e| panic!("{w:08x} (case {i}): {e}"));
        }
    }

    #[test]
    fn fast_arms_equal_the_interpreter() {
        run_all();
    }

    /// The classes in a program, the budget ending at every instruction: tier 0, tier 1, the
    /// traces built per pc and the driver agree at each cut (L1).
    #[test]
    fn a_budget_that_ends_at_every_instruction_of_the_fast_classes_equals_the_interpreter() {
        use crate::machine::sb::difftest::l1_case;
        let words = [
            0xE0B3_2594, // umlals r2, r3, r4, r5
            0xE0C7_6594, // smull r6, r7, r4, r5
            0xE16F_8F14, // clz r8, r4
            0xE3B0_1000, // movs r1, #0 (Z set)
            0x0B00_0000, // bleq +0
            0x1B00_0000, // blne +0
            0xE1A0_0000, // nop
            0xE8BD_8030, // ldmfd sp!, {r4, r5, pc}
            0xEAFF_FFFE, // b .
        ];
        for seed in 0..6u64 {
            for budget in 1..=14u64 {
                l1_case(&words, seed, budget, 0, None)
                    .unwrap_or_else(|e| panic!("seed {seed} budget {budget}: {e}"));
            }
        }
    }

    #[test]
    fn fast_arms_kill_every_mutant() {
        use crate::machine::sb::mutants::with;
        use std::panic::{catch_unwind, AssertUnwindSafe};
        let survivors: Vec<_> = FAST_MUTANTS
            .iter()
            .filter(|(id, _)| catch_unwind(AssertUnwindSafe(|| with(*id, run_all))).is_ok())
            .collect();
        assert!(survivors.is_empty(), "survivors: {survivors:?}");
        let mut ids: Vec<u32> = FAST_MUTANTS.iter().map(|m| m.0).collect();
        ids.dedup();
        assert_eq!(ids.len(), FAST_MUTANTS.len());
        assert!(ids.iter().all(|id| (670..=699).contains(id)));
    }

    #[test]
    fn a_class_the_arms_do_not_model_falls_back_to_the_interpreter() {
        let mut r = [0u32; 16];
        let mut f = 0u8;
        for w in [
            0xE0C0_1392, // umull with pc-free regs but opcode 6 is fine: control below
            0xE0C1_F392, // pc as RdLo
            0xF0C0_1392, // cond 0xF
            0xE16F_F011, // clz with rd = pc
            0xE12F_FF1E, // bx lr: not a class
        ] {
            let before = (r, f);
            let handled = pure(&mut r, &mut f, w);
            if w == 0xE0C0_1392 {
                assert!(handled, "a plain smull is an arm");
            } else {
                assert!(!handled, "{w:08x}");
                assert_eq!((r, f), before);
            }
        }
        let mut cpu = Cpu::new();
        let mut bus = crate::machine::SysBus::new();
        for w in [
            0xE8BD_8030 | 15 << 16,
            0xE8FD_8030,
            0xF8BD_8030,
            0xE8BD_0030,
        ] {
            let mut u = Uop::new(crate::machine::sb::uop::k::GENERIC_END, 0x1000);
            u.imm = w;
            assert!(
                !ender(&mut cpu, &mut bus, 0, &u),
                "{w:08x}: rn is pc, S set, cond 0xF, no pc in the list, clz into pc"
            );
        }
    }
}
