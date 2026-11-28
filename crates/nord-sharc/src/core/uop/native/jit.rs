//! The Cranelift module that owns the code of the native blocks.
//!
//! OWNER: W4-NCORE. One [`NativeModule`] per engine (it lives in the `NativeTable`). Blocks are
//! defined one by one and finalized together ([`NativeModule::finalize`]), then their entry
//! addresses are read. The ISA flags are those of `core/jit.rs` (speed, no PIC); the functions
//! are `Linkage::Local`, nothing is imported by name (handlers and helpers are called through
//! constant addresses), so the module needs no symbol table.
use super::block::{build, BlockDesc, Built};
use cranelift_codegen::ir::{types, AbiParam, Signature};
use cranelift_codegen::settings::{self, Configurable};
use cranelift_frontend::{FunctionBuilder, FunctionBuilderContext};
use cranelift_jit::{JITBuilder, JITModule};
use cranelift_module::{FuncId, Linkage, Module};

/// The Cranelift optimization level. `speed` in a normal build. A test build compiles hundreds
/// of small blocks per test, so it defaults to `none` (the IR and the exits are the same, only
/// the instruction selection and the egraph passes differ); `NORD_UOP_NATIVE_OPT=speed` runs the
/// whole suite on the optimized code, which is how the release gate runs it.
fn opt_level() -> &'static str {
    #[cfg(test)]
    {
        match std::env::var("NORD_UOP_NATIVE_OPT").as_deref() {
            Ok("speed") => "speed",
            _ => "none",
        }
    }
    #[cfg(not(test))]
    {
        "speed"
    }
}

/// The code memory of one engine.
pub struct NativeModule {
    module: JITModule,
    sig: Signature,
    fbc: FunctionBuilderContext,
    count: usize,
    pending: bool,
}

/// A block defined in the module, not yet finalized.
pub(crate) struct Defined {
    pub id: FuncId,
    pub built: Built,
}

impl NativeModule {
    /// A module for the host ISA.
    pub fn new() -> Result<Self, String> {
        let mut flags = settings::builder();
        for (k, v) in [
            ("opt_level", opt_level()),
            ("use_colocated_libcalls", "false"),
            ("is_pic", "false"),
        ] {
            flags.set(k, v).map_err(|e| e.to_string())?;
        }
        let isa = cranelift_native::builder()
            .map_err(|e| e.to_string())?
            .finish(settings::Flags::new(flags))
            .map_err(|e| e.to_string())?;
        let module = JITModule::new(JITBuilder::with_isa(
            isa,
            cranelift_module::default_libcall_names(),
        ));
        let mut sig = module.make_signature();
        let p = module.target_config().pointer_type();
        sig.params.push(AbiParam::new(p));
        sig.params.push(AbiParam::new(p));
        sig.returns.push(AbiParam::new(types::I32));
        Ok(NativeModule {
            module,
            sig,
            fbc: FunctionBuilderContext::new(),
            count: 0,
            pending: false,
        })
    }

    /// Emits and defines the function of block `d`. The function is callable only after
    /// [`NativeModule::finalize`].
    pub(crate) fn define(&mut self, d: &BlockDesc<'_>) -> Result<Defined, String> {
        let ptr = self.module.target_config().pointer_type();
        let cc = self.module.isa().default_call_conv();
        let mut ctx = self.module.make_context();
        ctx.func.signature = self.sig.clone();
        let built = {
            let mut fb = FunctionBuilder::new(&mut ctx.func, &mut self.fbc);
            let r = build(&mut fb, d, ptr, cc);
            fb.finalize();
            r
        };
        let built = match built {
            Ok(b) => b,
            Err(e) => {
                self.module.clear_context(&mut ctx);
                return Err(e);
            }
        };
        let name = format!("nb{}", self.count);
        self.count += 1;
        let id = self
            .module
            .declare_function(&name, Linkage::Local, &self.sig)
            .map_err(|e| e.to_string())?;
        #[cfg(test)]
        let want_disasm = std::env::var_os("NORD_UOP_NATIVE_DISASM").is_some();
        #[cfg(test)]
        ctx.set_disasm(want_disasm);
        let r = self.module.define_function(id, &mut ctx);
        #[cfg(test)]
        if want_disasm {
            if let Some(v) = ctx.compiled_code().and_then(|c| c.vcode.as_ref()) {
                eprintln!("native-disasm {name}:\n{v}");
            }
        }
        self.module.clear_context(&mut ctx);
        r.map_err(|e| format!("{e:?}"))?;
        self.pending = true;
        Ok(Defined { id, built })
    }

    /// Makes every defined function executable.
    pub fn finalize(&mut self) -> Result<(), String> {
        if self.pending {
            self.module
                .finalize_definitions()
                .map_err(|e| e.to_string())?;
            self.pending = false;
        }
        Ok(())
    }

    /// The entry address of a finalized function.
    pub(crate) fn address(&self, d: &Defined) -> usize {
        self.module.get_finalized_function(d.id) as usize
    }

    /// Functions defined so far.
    pub fn functions(&self) -> usize {
        self.count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::uop::native::emit::EmitCfg;
    use crate::core::uop::types::{Handler, Uop, UopKind};

    /// One NOP block compiles, finalizes and has a non-null entry; a second one gets another.
    #[test]
    fn a_block_compiles_and_gets_an_entry_address() {
        let mut m = NativeModule::new().expect("module");
        let h: Vec<Handler> = crate::core::uop::hot::UopHot::handler_table().into_vec();
        let uops = [Uop::new(UopKind::NOP, 1, 0x12_0000, 0, 0)];
        let d = BlockDesc {
            uops: &uops,
            cum: &[0],
            need: 1,
            fin: &[(0x12_0001, false)],
            handlers: &h,
            cfg: EmitCfg::default(),
        };
        let a = m.define(&d).expect("defined");
        let b = m.define(&d).expect("defined");
        m.finalize().expect("finalized");
        assert_ne!(m.address(&a), 0);
        assert_ne!(m.address(&a), m.address(&b));
        assert_eq!((m.functions(), a.built.modes.len()), (2, 1));
    }

    #[test]
    fn a_refused_block_defines_nothing() {
        let mut m = NativeModule::new().unwrap();
        let h: Vec<Handler> = Vec::new();
        let d = BlockDesc {
            uops: &[],
            cum: &[],
            need: 0,
            fin: &[],
            handlers: &h,
            cfg: EmitCfg::default(),
        };
        assert!(m.define(&d).is_err());
        assert_eq!(m.functions(), 0);
        assert!(m.finalize().is_ok());
    }
}
