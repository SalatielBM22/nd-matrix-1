//! The exits of a native block function: the return codes, the cold paths of a non-`Ok` result
//! and the room check that hands the rest of a block to Tier 1.
//!
//! OWNER: W4-NCORE. The rules are those of `block.rs` (items 3 and 5) and of `exec/dispatch.rs`:
//! `Fault`, `Guard` and `Slow` before the uop's steps count, `Jump` and `Smc` after, anything that
//! is no exit code is `Slow`, a `Smc` runs the `UF_FIN`/`UF_CB` tail first and a `finish_step` that
//! moved the pc turns it into `Jump`.
use super::block::Gen;
use super::ctx::{CTX_DONE, CTX_EXIT_IDX, CTX_ROOM};
use super::mutant::{on, NMutant};
use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::{types, InstBuilder, MemFlags, Value};

/// The return code that hands the rest of the block to the Tier 1 checked loop. Outside the
/// range of the `Exit` codes (0 to 5).
pub const DEOPT: u32 = 6;

impl Gen<'_, '_> {
    /// Returns `code` with `exit_idx = idx` and `done = done`.
    pub(super) fn exit_const(&mut self, code: u32, idx: u32, done: u32) {
        let done = done + u32::from(on(NMutant::DoneOffByOne) && code != 0);
        let (nctx, fb) = (self.env.nctx, &mut *self.env.fb);
        let (i, d) = (
            fb.ins().iconst(types::I32, i64::from(idx)),
            fb.ins().iconst(types::I32, i64::from(done)),
        );
        fb.ins()
            .store(MemFlags::trusted(), i, nctx, CTX_EXIT_IDX as i32);
        fb.ins()
            .store(MemFlags::trusted(), d, nctx, CTX_DONE as i32);
        let c = fb.ins().iconst(types::I32, i64::from(code));
        fb.ins().return_(&[c]);
    }
    /// Like [`Self::exit_const`] with a dynamic code.
    pub(super) fn exit_dyn(&mut self, code: Value, idx: u32, done: u32) {
        let (nctx, fb) = (self.env.nctx, &mut *self.env.fb);
        let (i, d) = (
            fb.ins().iconst(types::I32, i64::from(idx)),
            fb.ins().iconst(types::I32, i64::from(done)),
        );
        fb.ins()
            .store(MemFlags::trusted(), i, nctx, CTX_EXIT_IDX as i32);
        fb.ins()
            .store(MemFlags::trusted(), d, nctx, CTX_DONE as i32);
        fb.ins().return_(&[code]);
    }
    /// The exits of a non-`Ok` result `e` of uop `i`.
    pub(super) fn cold(&mut self, i: usize, e: Value, tail: bool, done0: u32, steps: u32) {
        let (jump, not_jump, smc, ran) = {
            let fb = &mut *self.env.fb;
            (
                fb.create_block(),
                fb.create_block(),
                fb.create_block(),
                fb.create_block(),
            )
        };
        let is_jump = self.env.fb.ins().icmp_imm(IntCC::Equal, e, 1);
        self.env.fb.ins().brif(is_jump, jump, &[], not_jump, &[]);
        self.begin(jump);
        self.exit_const(1, i as u32, done0 + steps);
        self.begin(not_jump);
        let is_smc = self.env.fb.ins().icmp_imm(IntCC::Equal, e, 4);
        self.env.fb.ins().brif(is_smc, smc, &[], ran, &[]);
        // the uop did not run: Fault and Guard keep their code, everything else is Slow
        self.begin(ran);
        let fb = &mut *self.env.fb;
        let (is2, is3) = (
            fb.ins().icmp_imm(IntCC::Equal, e, 2),
            fb.ins().icmp_imm(IntCC::Equal, e, 3),
        );
        let keep = fb.ins().bor(is2, is3);
        let slow = fb.ins().iconst(types::I32, 5);
        let code = fb.ins().select(keep, e, slow);
        self.exit_dyn(code, i as u32, done0);
        // Smc: the uop ran, its tail runs, a finish_step that moved the pc wins
        self.begin(smc);
        if tail {
            let j = self.after(i);
            let (jump2, plain) = (self.env.fb.create_block(), self.env.fb.create_block());
            self.env.fb.ins().brif(j, jump2, &[], plain, &[]);
            self.begin(jump2);
            self.exit_const(1, i as u32, done0 + steps);
            self.begin(plain);
        }
        self.exit_const(4, i as u32, done0 + steps);
    }
    /// Leaves with [`DEOPT`] when `ctx.room` is lower than the steps of the block.
    pub(super) fn room_check(&mut self, i: usize, done: u32) {
        let (nctx, need) = (self.env.nctx, self.d.need);
        let fb = &mut *self.env.fb;
        let room = fb
            .ins()
            .load(types::I32, MemFlags::trusted(), nctx, CTX_ROOM as i32);
        let low = fb
            .ins()
            .icmp_imm(IntCC::UnsignedLessThan, room, i64::from(need));
        let (deopt, cont) = (fb.create_block(), fb.create_block());
        fb.set_cold_block(deopt);
        fb.ins().brif(low, deopt, &[], cont, &[]);
        self.begin(deopt);
        self.exit_const(DEOPT, i as u32 + 1, done);
        self.begin(cont);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_deopt_code_is_outside_the_exit_codes() {
        assert!(crate::core::uop::types::Exit::from_u32(DEOPT).is_none());
    }
}
