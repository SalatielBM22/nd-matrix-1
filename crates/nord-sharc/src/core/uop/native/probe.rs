//! A one-function JIT for unit tests of IR fragments against their Rust originals.
//!
//! OWNER: W4-NCORE (test build only). [`Probe::new`] compiles `fn(*mut Core, u32) -> u32` whose
//! body the caller builds with an [`Env`] (the core pointer is both base pointers), so a
//! fragment such as the store guard of `inline_move.rs` can be called on many core states and
//! compared with the interpreter-side function it reproduces.
use super::emit::{EmitCfg, Env};
use crate::core::Core;
use cranelift_codegen::ir::{types, AbiParam, InstBuilder, Value};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{Linkage, Module};

/// A compiled fragment.
pub(crate) struct Probe {
    // kept alive: the code lives in the module
    module: Option<JITModule>,
    f: unsafe extern "C" fn(*mut Core, u32) -> u32,
}

impl Probe {
    /// Compiles `build(env, arg) -> i32` where `arg` is the `u32` argument.
    pub fn new(build: impl FnOnce(&mut Env<'_, '_>, Value) -> Value) -> Probe {
        let mut flags = settings::builder();
        flags.set("opt_level", "none").unwrap();
        flags.set("is_pic", "false").unwrap();
        let isa = cranelift_native::builder()
            .unwrap()
            .finish(settings::Flags::new(flags))
            .unwrap();
        let mut module = JITModule::new(JITBuilder::with_isa(
            isa,
            cranelift_module::default_libcall_names(),
        ));
        let ptr = module.target_config().pointer_type();
        let mut sig = module.make_signature();
        sig.params.push(AbiParam::new(ptr));
        sig.params.push(AbiParam::new(types::I32));
        sig.returns.push(AbiParam::new(types::I32));
        let id = module
            .declare_function("probe", Linkage::Local, &sig)
            .unwrap();
        let mut ctx = module.make_context();
        ctx.func.signature = sig;
        let mut fbc = FunctionBuilderContext::new();
        {
            let mut fb = FunctionBuilder::new(&mut ctx.func, &mut fbc);
            let b = fb.create_block();
            fb.append_block_params_for_function_params(b);
            fb.switch_to_block(b);
            fb.seal_block(b);
            let (core, arg) = (fb.block_params(b)[0], fb.block_params(b)[1]);
            let cc = module.isa().default_call_conv();
            let mut env = Env::new(&mut fb, core, core, ptr, cc, EmitCfg::default());
            let r = build(&mut env, arg);
            env.fb.ins().return_(&[r]);
            fb.finalize();
        }
        module.define_function(id, &mut ctx).unwrap();
        module.finalize_definitions().unwrap();
        let p = module.get_finalized_function(id);
        // SAFETY: the function was just compiled with exactly this signature.
        let f = unsafe {
            std::mem::transmute::<*const u8, unsafe extern "C" fn(*mut Core, u32) -> u32>(p)
        };
        Probe {
            module: Some(module),
            f,
        }
    }

    /// Runs the fragment on `core` with `arg`.
    pub fn call(&self, core: &mut Core, arg: u32) -> u32 {
        // SAFETY: `core` is a live core; the fragment only reads it.
        unsafe { (self.f)(core, arg) }
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        if let Some(m) = self.module.take() {
            // SAFETY: the probe is the only user of its code and is being dropped.
            unsafe { m.free_memory() };
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::support::core_with;

    #[test]
    fn a_probe_reads_core_fields_through_the_env() {
        let p = Probe::new(|env, arg| {
            let r3 = env.reg(super::super::ctx::CORE_R, 3);
            env.fb.ins().iadd(r3, arg)
        });
        let mut c = core_with(&[0x0001]);
        c.r[3] = 40;
        assert_eq!(p.call(&mut c, 2), 42);
    }
}
