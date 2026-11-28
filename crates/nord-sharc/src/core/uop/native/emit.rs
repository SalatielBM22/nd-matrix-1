//! The emitter interface: how a uop becomes Cranelift IR.
//!
//! OWNER: W4-NCORE. An [`Emitter`] tries to emit a uop inline into the function under
//! construction. It answers [`Inline::No`] and emits nothing (the caller then emits a call of the
//! Tier 1 handler), or it emits a body and says how that body exits. An inline body may check
//! its preconditions first and branch to [`Env::fallback`] when one fails; the fallback block is
//! the call of the same Tier 1 handler, entered with the core untouched, so a failed guard is
//! exact by construction. Every guard of a body is evaluated before the body writes anything.
//!
//! [`Env`] carries the builder, the two base pointers (`Core` and the `NativeCtx`) and small
//! helpers for loads and stores at the offsets of `ctx.rs`.
use super::helpers::native_quiet;
use cranelift_codegen::ir::condcodes::IntCC;
use cranelift_codegen::ir::{types, AbiParam, Block, InstBuilder, MemFlags, SigRef, Type, Value};
use cranelift_codegen::isa::CallConv;
use cranelift_frontend::FunctionBuilder;

use crate::core::uop::types::Uop;

/// How an inline body of a uop leaves.
pub(crate) enum Inline {
    /// Not emitted: the caller emits the handler call.
    No,
    /// Emitted; the uop exits `Ok`.
    Ok,
    /// Emitted; the `Exit` code (an `i32` value) is dynamic: `Ok` or `Jump`.
    Exit(Value),
}

/// Inline emission of one uop.
pub(crate) trait Emitter {
    /// Emits `u` into `env` or declines.
    fn try_emit(&mut self, env: &mut Env<'_, '_>, u: &Uop) -> Inline;
}

/// The emitter of call-threaded code: every uop stays a handler call.
pub(crate) struct CallThreaded;

impl Emitter for CallThreaded {
    fn try_emit(&mut self, _env: &mut Env<'_, '_>, _u: &Uop) -> Inline {
        Inline::No
    }
}

/// What the emitters may use of the engine configuration.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EmitCfg {
    /// `native::FAM_*` bit set of the inline families.
    pub families: u32,
}

impl EmitCfg {
    /// Whether family bit `f` is on.
    pub fn has(self, f: u32) -> bool {
        self.families & f != 0
    }
}

/// The function under construction, as the emitters see it.
pub(crate) struct Env<'a, 'b> {
    pub fb: &'a mut FunctionBuilder<'b>,
    /// `*mut Core`.
    pub core: Value,
    /// `*mut NativeCtx` (also the `*mut UopCtx` of the handlers).
    pub nctx: Value,
    pub ptr: Type,
    pub cfg: EmitCfg,
    /// The SRAM base pointer, loaded once in the entry block (it dominates every uop).
    pub sram: Option<Value>,
    cc: CallConv,
    sig_quiet: Option<SigRef>,
    /// Calls of `native_quiet` emitted for the uop in progress (the caller reads and resets it).
    pub helpers: u32,
    fallback: Option<Block>,
}

impl<'a, 'b> Env<'a, 'b> {
    pub fn new(
        fb: &'a mut FunctionBuilder<'b>,
        core: Value,
        nctx: Value,
        ptr: Type,
        cc: CallConv,
        cfg: EmitCfg,
    ) -> Self {
        Env {
            fb,
            core,
            nctx,
            ptr,
            cfg,
            sram: None,
            cc,
            sig_quiet: None,
            helpers: 0,
            fallback: None,
        }
    }

    /// `native_quiet(core)`: an `i8` truth value, true when no loop frame and no delayed branch
    /// is pending (see `helpers.rs`).
    pub fn quiet(&mut self) -> Value {
        let sig = match self.sig_quiet {
            Some(s) => s,
            None => {
                let mut sig = cranelift_codegen::ir::Signature::new(self.cc);
                sig.params.push(AbiParam::new(self.ptr));
                sig.returns.push(AbiParam::new(types::I32));
                let s = self.fb.import_signature(sig);
                self.sig_quiet = Some(s);
                s
            }
        };
        let f = self
            .fb
            .ins()
            .iconst(self.ptr, native_quiet as *const () as usize as i64);
        let call = self.fb.ins().call_indirect(sig, f, &[self.core]);
        self.helpers += 1;
        let r = self.fb.inst_results(call)[0];
        self.fb.ins().icmp_imm(IntCC::NotEqual, r, 0)
    }

    /// The block that calls the Tier 1 handler of the uop being emitted (created on first use).
    pub fn fallback(&mut self) -> Block {
        *self.fallback.get_or_insert_with(|| self.fb.create_block())
    }

    /// Whether a guard of the uop in progress created the fallback.
    pub fn has_fallback(&self) -> bool {
        self.fallback.is_some()
    }

    /// Takes the fallback block of the uop in progress, if a guard created one.
    pub fn take_fallback(&mut self) -> Option<Block> {
        self.fallback.take()
    }

    /// Continues in a new block when `ok` (an `i8` truth value) holds, else branches to the
    /// fallback. The current block ends; emission continues in the new one.
    pub fn guard(&mut self, ok: Value) {
        let cont = self.fb.create_block();
        let fb = self.fallback();
        self.fb.ins().brif(ok, cont, &[], fb, &[]);
        self.fb.switch_to_block(cont);
        self.fb.seal_block(cont);
    }

    /// `i32` constant.
    pub fn c32(&mut self, v: u32) -> Value {
        self.fb.ins().iconst(types::I32, i64::from(v))
    }

    /// `i64` constant.
    pub fn c64(&mut self, v: u64) -> Value {
        self.fb.ins().iconst(types::I64, v as i64)
    }

    /// `i32` load at `base + off`.
    pub fn ld32(&mut self, base: Value, off: usize) -> Value {
        self.fb
            .ins()
            .load(types::I32, MemFlags::trusted(), base, off as i32)
    }

    /// `i64` load at `base + off`.
    pub fn ld64(&mut self, base: Value, off: usize) -> Value {
        self.fb
            .ins()
            .load(types::I64, MemFlags::trusted(), base, off as i32)
    }

    /// A `bool` byte at `base + off` as an `i32` 0 or 1.
    pub fn ld_bool(&mut self, base: Value, off: usize) -> Value {
        let b = self
            .fb
            .ins()
            .load(types::I8, MemFlags::trusted(), base, off as i32);
        self.fb.ins().uextend(types::I32, b)
    }

    /// Stores an `i32` at `base + off`.
    pub fn st32(&mut self, base: Value, off: usize, v: Value) {
        self.fb
            .ins()
            .store(MemFlags::trusted(), v, base, off as i32);
    }

    /// Stores the low byte of an `i32` truth value (0 or 1) at `base + off`.
    pub fn st_bool(&mut self, base: Value, off: usize, v: Value) {
        let b = self.fb.ins().ireduce(types::I8, v);
        self.fb
            .ins()
            .store(MemFlags::trusted(), b, base, off as i32);
    }

    /// Stores the byte `v` at `base + off`.
    pub fn st8(&mut self, base: Value, off: usize, v: u8) {
        let b = self.fb.ins().iconst(types::I8, i64::from(v));
        self.fb
            .ins()
            .store(MemFlags::trusted(), b, base, off as i32);
    }

    /// `core.<array>[idx]` as `i32`: the offset of the array plus `4 * idx`.
    pub fn reg(&mut self, array: usize, idx: usize) -> Value {
        let core = self.core;
        self.ld32(core, array + 4 * idx)
    }

    /// Stores `v` in `core.<array>[idx]`.
    pub fn set_reg(&mut self, array: usize, idx: usize, v: Value) {
        let core = self.core;
        self.st32(core, array + 4 * idx, v);
    }

    /// `i8` truth value of `a <cc> b` (both `i32`).
    pub fn cmp(&mut self, cc: IntCC, a: Value, b: Value) -> Value {
        self.fb.ins().icmp(cc, a, b)
    }

    /// `i8` truth value of `a <cc> imm`.
    pub fn cmp_imm(&mut self, cc: IntCC, a: Value, imm: u32) -> Value {
        self.fb.ins().icmp_imm(cc, a, i64::from(imm as i32))
    }

    /// An `i32` 0 or 1 from an `i8` truth value.
    pub fn b2i(&mut self, b: Value) -> Value {
        self.fb.ins().uextend(types::I32, b)
    }

    /// An `i8` truth value from an `i32` 0 or 1.
    pub fn i2b(&mut self, v: Value) -> Value {
        self.fb.ins().icmp_imm(IntCC::NotEqual, v, 0)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::core::uop::types::UopKind;
    use cranelift_codegen::ir::Function;
    use cranelift_frontend::FunctionBuilderContext;

    /// An `Env` over an empty function, for the tests of emitters that need no generated code.
    pub(crate) fn with_env<R>(f: impl FnOnce(&mut Env<'_, '_>) -> R) -> R {
        let (mut func, mut ctx) = (Function::new(), FunctionBuilderContext::new());
        let mut fb = FunctionBuilder::new(&mut func, &mut ctx);
        let b = fb.create_block();
        fb.append_block_params_for_function_params(b);
        fb.switch_to_block(b);
        let v = fb.ins().iconst(types::I64, 0);
        let mut env = Env::new(
            &mut fb,
            v,
            v,
            types::I64,
            CallConv::SystemV,
            EmitCfg::default(),
        );
        f(&mut env)
    }

    #[test]
    fn the_call_threaded_emitter_declines_every_uop() {
        let declined = with_env(|env| {
            let u = Uop::new(UopKind::NOP, 1, 0, 0, 0);
            matches!(CallThreaded.try_emit(env, &u), Inline::No)
        });
        assert!(declined);
    }

    #[test]
    fn a_guard_creates_the_fallback_once_and_continues_in_a_new_block() {
        with_env(|env| {
            let a = env.c32(5);
            let ok = env.cmp_imm(IntCC::Equal, a, 5);
            env.guard(ok);
            let first = env.take_fallback().expect("the guard created it");
            assert!(env.take_fallback().is_none(), "taken once");
            let ok = env.cmp_imm(IntCC::Equal, a, 6);
            env.guard(ok);
            assert_ne!(
                env.take_fallback(),
                Some(first),
                "a new fallback after take"
            );
        });
    }

    #[test]
    fn the_config_reports_the_families_that_are_on() {
        let c = EmitCfg { families: 0b101 };
        assert!(c.has(1) && !c.has(2) && c.has(4));
    }
}
