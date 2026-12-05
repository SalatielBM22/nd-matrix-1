//! Tests of the lowering of the move family (`form.rs`): which instruction becomes which uop.
//!
//! OWNER: W2-MOVE (the fused and conditional forms: W2-DRIVE, perf rounds 1 and 2).
use super::*;
use crate::core::support::core_with;
use crate::core::uop::config::UopConfig;
use crate::core::uop::exec::h_move::layout::{
    a_ii, a_mi, a_ureg, cond_code, dual_sides, fused_compute_a, fused_compute_kind, fused_imm,
    CLASS_OTHER, CLASS_R, CLASS_S, COND_XFER_BASE, FUSED_REG_SWAP,
};
use crate::core::uop::lower::decode::decode_at;
use crate::core::uop::lower::float;

/// The uop the move family makes of the first instruction of `program`.
fn lower_one(program: &[u16], simd: bool) -> Option<Uop> {
    lower_owing(program, simd, 0)
}

/// [`lower_one`] in a block that owes `owed` delay slots.
fn lower_owing(program: &[u16], simd: bool, owed: u8) -> Option<Uop> {
    let mut core = core_with(program);
    let pc = core.pc;
    let insn = decode_at(&mut core, pc);
    let cfg = UopConfig::default();
    let cx = LowerCtx {
        cfg: &cfg,
        stop_pc: None,
        simd,
        isa: false,
    };
    let mut b = BlockBuilder::new(pc, simd, false);
    b.owe_slots(owed);
    lowered(&cx, &insn, &b)
}

#[test]
fn a_dag_load_picks_mode_and_class_and_keeps_the_length_in_a() {
    // R0 = DM(I2, M2): type 3c, post-modify (see moves.rs tests)
    let p = (0b1001u16 << 12) | (2 << 9) | (2 << 6) | (1 << 4);
    let u = lower_one(&[p], false).unwrap();
    assert_eq!(UopKind(u.h), xfer_kind(false, POST_M, CLASS_R));
    assert_eq!((a_ii(u.a), a_mi(u.a), a_ureg(u.a)), (2, 2, 0));
    assert_eq!((u.a >> 30, u.steps, u.flags, u.b), (1, 1, 0, 0));
    // the store form and SIMD
    let u = lower_one(&[p | 0x20], true).unwrap();
    assert_eq!(UopKind(u.h), xfer_kind(true, POST_M, CLASS_R));
    assert_eq!(u.flags, UF_SIMD);
}

#[test]
fn a_register_class_decides_the_kind_and_a_system_register_is_declined() {
    // type 15b `<ureg> = DM(0, I7)` with the register field patched (9e08 0c00: I8 = DM(0, I7))
    let with = |ureg: u16| [0x9e08, ureg << 7];
    let class = |ureg| lower_one(&with(ureg), false).map(|u| UopKind(u.h));
    assert_eq!(class(0x03), Some(xfer_kind(false, PRE_IMM, CLASS_R)));
    assert_eq!(class(0x53), Some(xfer_kind(false, PRE_IMM, CLASS_S)));
    assert_eq!(class(0x18), Some(xfer_kind(false, PRE_IMM, CLASS_OTHER)));
    assert_eq!(class(0x60), None, "system registers stay Interp");
    assert_eq!(class(0x7F), None);
}

#[test]
fn what_the_handlers_cannot_reproduce_stays_with_the_interpreter() {
    assert!(lower_one(&[0x0001], false).is_none(), "NOP");
    assert!(lower_one(&[0x013e, 0x0000, 0x1312], false).is_none(), "ALU");
    // long-word store DM(0x92196) = R0 (LW)
    assert!(lower_one(&[0x1180, 0x0009, 0x2196], false).is_none(), "LW");
    assert!(
        lower_one(&[0x1100, 0x0009, 0x2196], false).is_some(),
        "the plain store"
    );
    // R3 = DM(...) with a compute (type 4a): 6a3f 218d a00f is a fused uop now when the
    // compute families take the compute, and stays Interp when they do not (opcode 0x03 of
    // the fixed ALU does not exist)
    assert!(
        lower_one(&[0x6a3f, 0x218d, 0x3300], false).is_none(),
        "no such compute"
    );
    assert!(lower_one(&[0x6c7e, 0x10bf], false).is_some());
    // a conditional move with a compute stays Interp (only the plain conditional twin exists)
    assert!(lower_one(
        &[0x6a3f & !(0x1F << 1) | (0x10 << 1), 0x218d, 0xa00f],
        false
    )
    .is_none());
}

#[test]
fn a_conditional_transfer_is_the_conditional_twin_with_its_condition_in_b() {
    // IF NE R1 = DM(I6, 2) (type 4b, cond field patched to 16): the twin of the plain kind
    let plain = lower_one(&[0x6c7e, 0x10bf], false).unwrap();
    let u = lower_one(&[0x6c7e & !(0x1F << 1) | (0x10 << 1), 0x10bf], false).unwrap();
    assert_eq!(conditional_of(UopKind(plain.h)).map(|k| k.0), Some(u.h));
    assert_eq!((cond_code(u.b), fused_imm(u.b)), (16, plain.b));
    assert_eq!((u.a, u.steps, u.flags), (plain.a, 1, 0));
    // the same in a PEy block, and with a post-modify through I7: the wrap flag is kept
    assert_eq!(
        lower_one(&[0x6c7e & !(0x1F << 1) | (0x10 << 1), 0x10bf], true)
            .unwrap()
            .flags,
        UF_SIMD
    );
    let wrap = lower_one(
        &[WRAP_I7[0] & !(0x1F << 1) | (0x10 << 1), WRAP_I7[1]],
        false,
    )
    .unwrap();
    assert_eq!(wrap.flags & UF_CB, UF_CB);
    // condition TRUE is the plain form
    assert!(UopKind(plain.h).0 < COND_XFER_BASE);
}

#[test]
fn a_move_with_a_compute_is_one_fused_uop_that_carries_the_compute() {
    // type 4a `R3 = DM(...)` with a compute (6a3f 218d a00f): the compute field is 0x0da00f,
    // which the float family takes as its own instruction; the same move without a compute
    // (6a3f 2180 0000) is the plain kind, and the fused uop is its twin
    let u = lower_one(&[0x6a3f, 0x218d, 0xa00f], false).expect("fused");
    let plain = lower_one(&[0x6a3f, 0x2180, 0x0000], false).expect("plain");
    assert_eq!(fused_of(UopKind(plain.h)).map(|k| k.0), Some(u.h));
    assert_eq!((u.steps, u.flags, u.a >> 30), (1, 0, 3));
    let (kind, a) = float::select(ComputeOp::decode(0x0d_a00f)).expect("a float compute");
    assert_eq!(fused_compute_kind(u.a), kind.0);
    assert_eq!(fused_compute_a(u.b), a, "the operand of the compute uop");
    assert_eq!(
        fused_imm(u.b),
        plain.b,
        "the immediate of the type 4 access"
    );
    assert_eq!(
        u.a & 0x7FFF,
        plain.a & 0x7FFF,
        "the move fields are the plain ones"
    );
    // PEy: the flag of the block, which the compute handler gets too
    assert_eq!(
        lower_one(&[0x6a3f, 0x218d, 0xa00f], true).unwrap().flags,
        UF_SIMD
    );
    // a conditional move, and a compute no family takes (fixed ALU opcode 0x03), stay with the
    // interpreter
    assert!(lower_one(&[0x6a3f & !(0x1F << 1) | 0x10 << 1, 0x218d, 0xa00f], false).is_none());
    assert!(lower_one(&[0x6a3f, 0x2180, 0x3300], false).is_none());
}

#[test]
fn the_first_delay_slot_keeps_a_move_with_a_compute_in_the_interpreter() {
    let p = [0x6a3f, 0x218d, 0xa00f];
    assert!(
        lower_owing(&p, false, 2).is_none(),
        "first slot of a delayed branch"
    );
    assert!(
        lower_owing(&p, false, 1).is_some(),
        "second slot: the last uop of the group"
    );
    assert!(
        lower_owing(&[0x6a3f, 0x2180, 0], false, 2).is_some(),
        "a move without a compute is not affected"
    );
}

/// `R1 = DM(I7, 2)` post-modify, type 4b: the wrap candidate of the conditional test.
const WRAP_I7: [u16; 2] = [0x6c7e & !(7 << 9) | 7 << 9, 0x10bf];

#[test]
fn only_a_post_modify_through_i7_or_i15_can_wrap() {
    // type 4b R1 = DM(I6, 2) post (6c7e 10bf): index bits 43..41 and bank bit 40 of the first
    // parcel, the U bit 38 (0x40) selects the post-modify
    let flag = |i: u16, bank: u16, post: bool| {
        let p0 = (0x6c7e & !(7 << 9) & !(1 << 8)) | i << 9 | bank << 8;
        let p0 = if post { p0 } else { p0 & !0x40 };
        lower_one(&[p0, 0x10bf], false).map(|u| u.flags & UF_CB != 0)
    };
    assert_eq!(flag(7, 0, true), Some(true), "I7 post-modify");
    assert_eq!(flag(7, 1, true), Some(true), "I15 post-modify");
    assert_eq!(flag(6, 0, true), Some(false));
    assert_eq!(flag(6, 1, true), Some(false), "I14");
    assert_eq!(
        flag(7, 0, false),
        Some(false),
        "pre-modify never updates the index"
    );
    assert_eq!(flag(7, 1, false), Some(false));
}

#[test]
fn immediates_and_register_moves_have_their_own_kinds() {
    // R14 = 0x3eb0f34d? type 17a: 0f0e 3eb0 f34d
    let u = lower_one(&[0x0f0e, 0x3eb0, 0xf34d], false).unwrap();
    assert_eq!(UopKind(u.h), load_imm_kind(CLASS_R));
    assert_eq!((a_ureg(u.a), u.a >> 30, u.b), (0x0e, 3, 0x3eb0_f34d));
    // type 17b M1 = 1 (16-bit immediate, sign extended)
    let u = lower_one(&[0x0fa1, 0x0001], false).unwrap();
    assert_eq!((UopKind(u.h), u.b), (load_imm_kind(CLASS_OTHER), 1));
    // a system register is declined: 0x6A
    assert!(lower_one(&[0x0F80 | 0x6A, 0x0001], false).is_none());
    // M6 = R1 (type 5b) and the swap with a compute (type 5a, not taken)
    let u = lower_one(&[0x703e, 0x933f], false).unwrap();
    assert_eq!(UopKind(u.h), REG_MOVE);
    assert_eq!(u.a & 0x3FFF_FFFF, 1 | 0x26 << 8);
    // R9 <-> S8 without a compute is taken; with one (7a3e 0480 1001) it is the fused swap
    // that carries the compute, and with one no family takes (opcode 0x03) it is not
    let u = lower_one(&[0x7a3e, 0x0480, 0x0000], false).unwrap();
    assert_eq!((UopKind(u.h), u.a & 0xFF), (REG_SWAP, 9 | 8 << 4));
    let u = lower_one(&[0x7a3e, 0x0480, 0x1001], false).unwrap();
    assert_eq!((UopKind(u.h), u.a & 0xFF), (FUSED_REG_SWAP, 9 | 8 << 4));
    assert_eq!(fused_compute_kind(u.a), 0x201, "the fixed ALU opcode 0x01");
    assert!(lower_one(&[0x7a3e, 0x0480, 0x0300], false).is_none());
}

#[test]
fn modifies_and_the_dual_move_carry_their_operands() {
    // type 7b: Id = MODIFY(Is, Mm) (043e 583f)
    let u = lower_one(&[0x043e, 0x583f], false).unwrap();
    assert_eq!(UopKind(u.h), MODIFY);
    assert_eq!(
        (a_ii(u.a), a_mi(u.a), u.a >> 8 & 15),
        (1, 1, 3),
        "src, dst, M3"
    );
    // type 19a: I0 = MODIFY(I0, 0x28) = 1600 0000 0028, and the BITREV form
    let u = lower_one(&[0x1600, 0x0000, 0x0028], false).unwrap();
    assert_eq!((UopKind(u.h), u.b, u.flags), (MODIFY_IMM, 0x28, 0));
    let u = lower_one(&[0x1600 | 0x80, 0x0000, 0x0028], false).unwrap();
    assert_eq!(UopKind(u.h), BITREV_IMM);
    // type 1b: dm(i6,m6)=r4, r0=pm(i15,m9) (3d89 c83f); PM through I15 can wrap
    let u = lower_one(&[0x3d89, 0xc83f], false).unwrap();
    assert_eq!(UopKind(u.h), DUAL);
    assert_eq!(u.flags & UF_CB, UF_CB);
    let (dm, pm) = dual_sides(u.a);
    assert_eq!((dm.i, dm.m, dm.reg, dm.write), (6, 6, 4, true));
    assert_eq!((pm.i, pm.m, pm.reg, pm.write), (15, 9, 0, false));
    // type 1a with a compute stays Interp (2cc0 921b c004)
    assert!(lower_one(&[0x2cc0, 0x921b, 0xc004], false).is_none());
}

/// A SHARC+ core flags the destination of `Id = MODIFY(Is, ..)` (`Core::modify_to`), so a modify
/// into I7 or I15 carries the wrap latch whatever its source is (ns4-nide); one between other
/// registers does not.
#[test]
fn a_modify_latches_the_wrap_when_its_destination_is_i7_or_i15() {
    let cb = |p: &[u16]| lower_one(p, false).map(|u| u.flags & UF_CB != 0);
    // type 19a `I7 = MODIFY(I3, 4)`, `I4 = MODIFY(I3, 4)` and `I7 = MODIFY(I7, 4)`
    assert_eq!(cb(&[0x1623, 0, 4]), Some(true), "into I7");
    assert_eq!(cb(&[0x1618, 0, 4]), Some(false), "I3 into I3");
    assert_eq!(cb(&[0x1607, 0, 4]), Some(true), "I7 into I7");
    // type 7b `i7 = modify(i6, m4)`-like word of the SHARC+ census (`043f a13f`)
    assert_eq!(cb(&[0x043f, 0xa13f]), Some(true));
}
