//! Inline emission of flow control (`FAM_FLOW`).
//!
//! OWNER: W5-NMOVE. `NOP` and the plain conditional jump:
//!
//! * `NOP` does nothing (`h_core::nop_handler`); the dispatch loop accounts its steps.
//! * `IF cond JUMP target` that is neither a call nor delayed (`h_flow/branch.rs::jump`). The
//!   handler takes the branch when the condition holds and ends with `end_step`: with no loop
//!   frame and no delayed branch pending the result pc is the destination, otherwise
//!   `finish_step` runs. The inline body asks `native_quiet` first (a `Vec` and an `Option`
//!   have no layout to read) and branches to the fallback when it is false, so `finish_step`
//!   stays the handler's. When quiet: the exit is `Ok` if the branch is not taken or the target
//!   is the fall-through pc, else `Jump` with `ctx.next_pc = target`.
//!
//! Calls, returns, delayed branches, indirect jumps and the `DO` loops are calls of their handlers:
//! they push or pop the call and loop stacks (`Vec`s) or set `pending`. The loop back-edge of
//! `UF_FIN` uops is `native_after` (`block.rs`), which has the decode lookup replaced by the
//! constants of the instruction.
use super::cond;
use super::ctx::CTX_NEXT_PC;
use super::emit::{Emitter, Env, Inline};
use super::mutant::{on, NMutant};
use super::FAM_FLOW;
use crate::core::uop::exec::h_flow::{pack::Branch, JUMP};
use crate::core::uop::types::{Uop, UopKind};
use cranelift_codegen::ir::InstBuilder;

/// The family bit that enables this emitter in `UopConfig::families`.
pub const FAMILY: u32 = FAM_FLOW;

/// Emitter of the inline flow family.
pub(crate) struct FlowInline;

impl Emitter for FlowInline {
    fn try_emit(&mut self, env: &mut Env<'_, '_>, u: &Uop) -> Inline {
        if u.h == UopKind::NOP.0 {
            return Inline::Ok;
        }
        if u.h != JUMP.0 {
            return Inline::No;
        }
        let b = Branch(u.b);
        let code = b.cond() as u32;
        if b.call() || b.delayed() || !cond::supported(code) {
            return Inline::No;
        }
        let next = u.pc.wrapping_add(b.len());
        if !on(NMutant::JumpIgnoresLoop) {
            let quiet = env.quiet();
            env.guard(quiet);
        }
        let target = if on(NMutant::JumpTarget) {
            u.a.wrapping_add(1)
        } else {
            u.a
        };
        if u.a == next && !on(NMutant::JumpTarget) {
            // taken or not, the destination is the fall-through pc
            return Inline::Ok;
        }
        let nctx = env.nctx;
        let t = env.c32(target);
        env.st32(nctx, CTX_NEXT_PC, t);
        let taken = if code == 31 {
            env.fb.ins().iconst(cranelift_codegen::ir::types::I32, 1)
        } else {
            let c = cond::value(env, false, code);
            let c = if on(NMutant::CondInverted) {
                env.fb.ins().bxor_imm(c, 1)
            } else {
                c
            };
            env.b2i(c)
        };
        // Exit::Jump is 1, Exit::Ok is 0
        Inline::Exit(taken)
    }
}

#[cfg(test)]
mod tests {
    use super::super::emit::tests::with_env;
    use super::*;
    use crate::core::uop::exec::h_flow::{JUMP_I, RET};

    #[test]
    fn exit_codes_are_the_taken_bit() {
        assert_eq!(
            (
                crate::core::uop::types::Exit::Ok as u32,
                crate::core::uop::types::Exit::Jump as u32
            ),
            (0, 1)
        );
        assert_eq!(FAMILY, 8);
    }

    #[test]
    fn calls_delayed_branches_indirect_jumps_returns_and_pin_conditions_are_declined() {
        let w = |c: u8, delayed: bool, call: bool| Branch::new(c, 3, delayed, call, false).0;
        let cases = [
            (JUMP, w(31, false, true)),
            (JUMP, w(31, true, false)),
            (JUMP, w(9, false, false)),
            (JUMP, w(15, false, false)),
            (JUMP_I, w(31, false, false)),
            (RET, w(31, false, false)),
        ];
        for (kind, b) in cases {
            let declined = with_env(|env| {
                let u = Uop::new(kind, 1, 0x12_0000, 0x12_0040, b);
                matches!(FlowInline.try_emit(env, &u), Inline::No)
            });
            assert!(declined, "{kind:?} {b:#x}");
        }
    }

    #[test]
    fn a_nop_is_inline_with_nothing_to_emit() {
        let ok = with_env(|env| {
            let u = Uop::new(UopKind::NOP, 1, 0, 0, 0);
            matches!(FlowInline.try_emit(env, &u), Inline::Ok) && !env.has_fallback()
        });
        assert!(ok);
    }
}
