//! The function of one native block: the dispatch protocol of `exec/dispatch.rs`, unrolled.
//!
//! OWNER: W4-NCORE. The generated function is `fn(*mut NativeCtx, *const Uop) -> u32`. It runs
//! the uops of one block from the first and returns an exit code of the handler ABI (0 `Ok` at
//! the end of the block, 1 `Jump`, 2 `Fault`, 3 `Guard`, 4 `Smc`, 5 `Slow`) or [`DEOPT`]; it writes
//! `ctx.exit_idx` and `ctx.done` and leaves the materialization (`pc`, `steps`) to `enter`, which
//! does it exactly as `dispatch::leave` does.
//!
//! Per uop, the rules of `dispatch::run` in the order it applies them:
//!
//! 1. `ctx.done` is the constant sum of the steps before the uop (`BlockDesc::cum`, checked
//!    against the running sum at emission); a call stores it first, because handlers read it.
//! 2. The uop runs inline (an [`Emitter`] took it) or as a call of its Tier 1 handler. An inline
//!    body with a guard that fails branches to the call of the same handler.
//! 3. A result other than `Ok` leaves: `Fault`, `Guard`, `Slow` (and any code that is no exit)
//!    before the uop's steps count, with `exit_idx = i`; `Jump` and `Smc` after them. `UF_FIN`
//!    and `UF_CB` are skipped for `Jump` (the dispatch loop does the same) and run for `Smc`.
//! 4. For `Ok`, `UF_FIN` and `UF_CB` run `native_after`; a `finish_step` that moved the pc leaves
//!    as `Jump`.
//! 5. After a uop that may have lowered `ctx.room` (any call, any `native_after`) the block
//!    compares the room with the steps of the whole block. If it is lower, the rest of the block
//!    must run with the room check before every uop, which is the Tier 1 checked loop: the
//!    function returns [`DEOPT`] with `exit_idx` the next uop, and `enter` continues there. The
//!    entry guard of the driver guarantees `room >= need` at the entry (`enter` sends a block
//!    that does not fit to the checked loop), so a function never has to check the room for the
//!    inline uops: they cannot lower it.
use super::cache::UopMode;
use super::ctx::{CTX_CORE, CTX_DONE, CTX_EXIT_IDX, CTX_ROOM, NCTX_FALLBACKS};
use super::emit::{EmitCfg, Emitter, Env, Inline};
use super::helpers::native_after;
use super::mutant::{on, NMutant};
use super::{inline_fixed, inline_flow, inline_move, FAM_FIXED, FAM_FLOW, FAM_MOVE};
use crate::core::uop::types::{Handler, Uop, UF_CB, UF_FIN};
use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::{types, AbiParam, Block, InstBuilder, MemFlags, SigRef, Type, Value};
use cranelift_codegen::isa::CallConv;
use cranelift_frontend::FunctionBuilder;

/// The return code that hands the rest of the block to the Tier 1 checked loop. Outside the
/// range of the `Exit` codes (0 to 5).
pub const DEOPT: u32 = 6;

/// Everything the emission of one block reads.
pub(crate) struct BlockDesc<'a> {
    pub uops: &'a [Uop],
    /// `Block::cum`: steps accounted before each uop.
    pub cum: &'a [u16],
    /// `Block::steps`: the room the block needs.
    pub need: u32,
    /// `(next pc, kind is T12a)` of the instruction of each uop (read when it has `UF_FIN`).
    pub fin: &'a [(u32, bool)],
    pub handlers: &'a [Handler],
    pub cfg: EmitCfg,
}

/// What emission learned about the block, for the table and the counters.
#[derive(Debug, Default)]
pub(crate) struct Built {
    pub modes: Vec<UopMode>,
    /// Calls of `native_after` or `native_quiet` per uop.
    pub helpers: Vec<u32>,
}

/// The emitters of the families `cfg` turns on, in the order they are tried.
fn emitters(cfg: EmitCfg) -> Vec<Box<dyn Emitter>> {
    let mut v: Vec<Box<dyn Emitter>> = Vec::new();
    if cfg.has(FAM_FIXED) {
        v.push(Box::new(inline_fixed::FixedInline));
    }
    if cfg.has(FAM_MOVE) {
        v.push(Box::new(inline_move::MoveInline));
    }
    if cfg.has(FAM_FLOW) {
        v.push(Box::new(inline_flow::FlowInline));
    }
    v
}

/// The signatures of the calls a block makes.
struct Sigs {
    handler: SigRef,
    after: SigRef,
}

struct Gen<'a, 'b> {
    env: Env<'a, 'b>,
    d: &'a BlockDesc<'a>,
    sigs: Sigs,
    uops_p: Value,
    n: usize,
}

/// Builds the function of block `d` into `fb`.
pub(crate) fn build(
    fb: &mut FunctionBuilder<'_>,
    d: &BlockDesc<'_>,
    ptr: Type,
    cc: CallConv,
) -> Result<Built, String> {
    check(d)?;
    let entry = fb.create_block();
    fb.append_block_params_for_function_params(entry);
    fb.switch_to_block(entry);
    fb.seal_block(entry);
    let (nctx, uops_p) = (fb.block_params(entry)[0], fb.block_params(entry)[1]);
    let core = fb
        .ins()
        .load(ptr, MemFlags::trusted(), nctx, CTX_CORE as i32);
    let sig = |fb: &mut FunctionBuilder<'_>, params: &[Type]| {
        let mut s = cranelift_codegen::ir::Signature::new(cc);
        s.params.extend(params.iter().map(|t| AbiParam::new(*t)));
        s.returns.push(AbiParam::new(types::I32));
        fb.import_signature(s)
    };
    let sigs = Sigs {
        handler: sig(fb, &[ptr, ptr]),
        after: sig(fb, &[ptr, ptr, types::I32, types::I32]),
    };
    let n = d.uops.len();
    // `NativeCtx::sram` does not change during a block: one load in the entry block, which
    // dominates every use, and a read-only one so the optimizer may share it
    let sram = fb.ins().load(
        ptr,
        MemFlags::trusted().with_readonly(),
        nctx,
        super::ctx::NCTX_SRAM as i32,
    );
    let mut env = Env::new(fb, core, nctx, ptr, cc, d.cfg);
    env.sram = Some(sram);
    let mut g = Gen {
        env,
        d,
        sigs,
        uops_p,
        n,
    };
    let mut ems = emitters(d.cfg);
    let mut built = Built::default();
    for i in 0..n {
        g.uop(i, &mut ems, &mut built);
    }
    let total = g.total_steps();
    g.exit_const(0, n as u32, total);
    Ok(built)
}

/// Refuses a block whose bookkeeping disagrees with the sum of its uops: the generated code
/// materializes constants derived from it.
fn check(d: &BlockDesc<'_>) -> Result<(), String> {
    if d.uops.is_empty() {
        return Err("empty block".into());
    }
    if d.cum.len() != d.uops.len() || d.fin.len() != d.uops.len() {
        return Err("cum or fin table does not match the uops".into());
    }
    let mut acc = 0u32;
    for (i, u) in d.uops.iter().enumerate() {
        if u32::from(d.cum[i]) != acc {
            return Err(format!(
                "cum[{i}] is {}, the running sum is {acc}",
                d.cum[i]
            ));
        }
        acc += u32::from(u.steps);
    }
    if acc != d.need {
        return Err(format!("block steps {} but the uops sum to {acc}", d.need));
    }
    Ok(())
}

impl Gen<'_, '_> {
    fn total_steps(&self) -> u32 {
        self.d.need
    }

    /// Returns `code` with `exit_idx = idx` and `done = done`.
    fn exit_const(&mut self, code: u32, idx: u32, done: u32) {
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
    fn exit_dyn(&mut self, code: Value, idx: u32, done: u32) {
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

    /// Starts block `b` (all its predecessors are emitted).
    fn begin(&mut self, b: Block) {
        self.env.fb.switch_to_block(b);
        self.env.fb.seal_block(b);
    }

    /// Calls the Tier 1 handler of uop `i` with `ctx.done` set; returns its answer.
    fn call(&mut self, i: usize) -> Value {
        let u = &self.d.uops[i];
        let addr = self.d.handlers.get(usize::from(u.h)).map_or(
            crate::core::uop::types::bail_handler as *const () as usize,
            |h| *h as usize,
        );
        let done = self.d.cum[i];
        let (nctx, fb) = (self.env.nctx, &mut *self.env.fb);
        let dv = fb.ins().iconst(types::I32, i64::from(done));
        fb.ins()
            .store(MemFlags::trusted(), dv, nctx, CTX_DONE as i32);
        let up = fb.ins().iadd_imm(self.uops_p, (i * 16) as i64);
        let f = fb.ins().iconst(self.env.ptr, addr as i64);
        let call = fb.ins().call_indirect(self.sigs.handler, f, &[nctx, up]);
        fb.inst_results(call)[0]
    }

    /// Ends the current block on the result `e` of uop `i`: a non-`Ok` result takes the cold
    /// exits, `Ok` goes on in a new block. `room` adds the room check of design 4.5 rule 5 on
    /// that path (a call may have lowered `ctx.room`).
    fn result(&mut self, i: usize, e: Value, tail: bool, room: bool) {
        let (done0, steps) = (u32::from(self.d.cum[i]), u32::from(self.d.uops[i].steps));
        let (ok, cold) = (self.env.fb.create_block(), self.env.fb.create_block());
        self.env.fb.set_cold_block(cold);
        self.env.fb.ins().brif(e, cold, &[], ok, &[]);
        self.begin(cold);
        self.cold(i, e, tail, done0, steps);
        self.begin(ok);
        if room && i + 1 < self.n && !on(NMutant::SkipRoomCheck) {
            self.room_check(i, done0 + steps);
        }
    }

    /// `native_after` for uop `i`: an `i8` truth value, true when it moved the pc.
    fn after(&mut self, i: usize) -> Value {
        let (next, t12a) = self.d.fin[i];
        let (nctx, fb) = (self.env.nctx, &mut *self.env.fb);
        let up = fb.ins().iadd_imm(self.uops_p, (i * 16) as i64);
        let f = fb
            .ins()
            .iconst(self.env.ptr, native_after as *const () as usize as i64);
        let (nx, t) = (
            fb.ins().iconst(types::I32, i64::from(next)),
            fb.ins().iconst(types::I32, i64::from(t12a)),
        );
        let call = fb
            .ins()
            .call_indirect(self.sigs.after, f, &[nctx, up, nx, t]);
        let r = fb.inst_results(call)[0];
        fb.ins().icmp_imm(IntCC::NotEqual, r, 0)
    }

    /// Emits uop `i`, its exit handling and the room check that follows it.
    ///
    /// Three shapes. An inline body with no guard and an `Ok` exit needs nothing after it. A call
    /// (no emitter took the uop) checks its result and then the room. An inline body with guards
    /// leaves its inline path straight into the continuation (it cannot raise an exit or lower
    /// the room) and puts the result test and the room check on the fallback path only. The
    /// continuation runs the `UF_FIN`/`UF_CB` tail and, when there is one, the room check for
    /// both paths.
    fn uop(&mut self, i: usize, ems: &mut [Box<dyn Emitter>], built: &mut Built) {
        let u = self.d.uops[i];
        let (done0, steps) = (u32::from(self.d.cum[i]), u32::from(u.steps));
        let tail = u.flags & (UF_FIN | UF_CB) != 0;
        self.env.helpers = 0;
        let mut taken = Inline::No;
        for e in ems.iter_mut() {
            taken = e.try_emit(&mut self.env, &u);
            if !matches!(taken, Inline::No) {
                break;
            }
        }
        let inline = !matches!(taken, Inline::No);
        let direct = matches!(taken, Inline::Ok) && !self.env.has_fallback();
        let mut guarded = false;
        if !direct {
            let cont = self.env.fb.create_block();
            match taken {
                Inline::No => {
                    let e = self.call(i);
                    // with a tail the room is checked after it (a wrap latch lowers the room)
                    self.result(i, e, tail, !tail);
                    self.env.fb.ins().jump(cont, &[]);
                }
                Inline::Ok => {
                    self.env.fb.ins().jump(cont, &[]);
                }
                Inline::Exit(v) => {
                    // the exit code is dynamic (`Ok` or `Jump`): no room to lower on this path
                    self.result(i, v, tail, false);
                    self.env.fb.ins().jump(cont, &[]);
                }
            }
            if let Some(fallback) = self.env.take_fallback() {
                guarded = true;
                self.begin(fallback);
                let (nctx, fb) = (self.env.nctx, &mut *self.env.fb);
                let c = fb
                    .ins()
                    .load(types::I64, MemFlags::trusted(), nctx, NCTX_FALLBACKS as i32);
                let c = fb.ins().iadd_imm(c, 1);
                fb.ins()
                    .store(MemFlags::trusted(), c, nctx, NCTX_FALLBACKS as i32);
                let e = self.call(i);
                // with a tail the room is checked once, after it, for both paths
                self.result(i, e, tail, !tail);
                self.env.fb.ins().jump(cont, &[]);
            }
            self.begin(cont);
        }
        built.modes.push(match (inline, guarded) {
            (false, _) => UopMode::Call,
            (true, false) => UopMode::Inline,
            (true, true) => UopMode::InlineGuarded,
        });
        let mut helpers = self.env.helpers;
        if tail {
            helpers += 1;
            let j = self.after(i);
            let (jump, cont) = (self.env.fb.create_block(), self.env.fb.create_block());
            self.env.fb.ins().brif(j, jump, &[], cont, &[]);
            self.begin(jump);
            self.exit_const(1, i as u32, done0 + steps);
            self.begin(cont);
            if (!inline || guarded || tail) && i + 1 < self.n && !on(NMutant::SkipRoomCheck) {
                self.room_check(i, done0 + steps);
            }
        }
        built.helpers.push(helpers);
    }

    /// The exits of a non-`Ok` result `e` of uop `i`.
    fn cold(&mut self, i: usize, e: Value, tail: bool, done0: u32, steps: u32) {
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
    fn room_check(&mut self, i: usize, done: u32) {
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
    use crate::core::uop::types::UopKind;

    fn desc<'a>(
        uops: &'a [Uop],
        cum: &'a [u16],
        fin: &'a [(u32, bool)],
        need: u32,
        h: &'a [Handler],
    ) -> BlockDesc<'a> {
        BlockDesc {
            uops,
            cum,
            need,
            fin,
            handlers: h,
            cfg: EmitCfg::default(),
        }
    }

    #[test]
    fn a_block_whose_tables_disagree_with_its_uops_is_refused() {
        let u = |s| Uop::new(UopKind::NOP, s, 0, 0, 0);
        let h: Vec<Handler> = Vec::new();
        let ok = [u(1), u(2)];
        let f = [(0, false); 2];
        assert!(check(&desc(&ok, &[0, 1], &f, 3, &h)).is_ok());
        assert!(check(&desc(&ok, &[0, 2], &f, 3, &h)).is_err(), "cum");
        assert!(check(&desc(&ok, &[0, 1], &f, 4, &h)).is_err(), "need");
        assert!(check(&desc(&ok, &[0], &f, 3, &h)).is_err(), "cum length");
        assert!(check(&desc(&[], &[], &[], 0, &h)).is_err(), "empty");
    }

    #[test]
    fn the_deopt_code_is_outside_the_exit_codes() {
        assert!(crate::core::uop::types::Exit::from_u32(DEOPT).is_none());
    }
}
