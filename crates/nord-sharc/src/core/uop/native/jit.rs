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
    /// `None` only inside `drop`.
    module: Option<JITModule>,
    sig: Signature,
    fbc: FunctionBuilderContext,
    count: usize,
    pending: bool,
}

impl Drop for NativeModule {
    /// Returns the code memory to the system. `JITModule` does not do it on drop (its memory
    /// provider leaks the mappings unless `free_memory` is called), and a test run that arms
    /// thousands of engines runs into the mapping limit of the process: `mprotect` then fails and
    /// blocks silently stay in Tier 1.
    fn drop(&mut self) {
        if let Some(m) = self.module.take() {
            // SAFETY: the module is dropped with the `NativeTable`, which lives in the `UopHot`
            // of one core; no generated function runs while the table is dropped (`enter` holds
            // `&UopHot` for the whole call, so it cannot overlap the drop), and no entry address
            // is used afterwards (the slots die with the table).
            unsafe { m.free_memory() };
            #[cfg(test)]
            FREED.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        }
    }
}

/// Modules whose memory was returned (test build only).
#[cfg(test)]
pub(crate) static FREED: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

/// A block defined in the module, not yet finalized.
pub(crate) struct Defined {
    pub id: FuncId,
    pub built: Built,
    /// Length and FNV-1a of the machine code Cranelift emitted for the function. `enter` compares
    /// it with the bytes at the entry address when a run exits without a valid index, which tells
    /// a stale instruction stream (memory is right, the run was wrong) from corrupted memory.
    pub image: (u32, u64),
}

/// FNV-1a 64 of `bytes`.
pub(crate) fn fnv1a(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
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
            module: Some(module),
            sig,
            fbc: FunctionBuilderContext::new(),
            count: 0,
            pending: false,
        })
    }

    /// Emits and defines the function of block `d`. The function is callable only after
    /// [`NativeModule::finalize`].
    pub(crate) fn define(&mut self, d: &BlockDesc<'_>) -> Result<Defined, String> {
        let module = self.module.as_mut().ok_or("module freed")?;
        let ptr = module.target_config().pointer_type();
        let cc = module.isa().default_call_conv();
        let mut ctx = module.make_context();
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
                module.clear_context(&mut ctx);
                return Err(e);
            }
        };
        let name = format!("nb{}", self.count);
        self.count += 1;
        let id = module
            .declare_function(&name, Linkage::Local, &self.sig)
            .map_err(|e| e.to_string())?;
        #[cfg(test)]
        let want_disasm = std::env::var_os("NORD_UOP_NATIVE_DISASM").is_some();
        #[cfg(test)]
        ctx.set_disasm(want_disasm);
        let r = module.define_function(id, &mut ctx);
        #[cfg(test)]
        if want_disasm {
            if let Some(v) = ctx.compiled_code().and_then(|c| c.vcode.as_ref()) {
                eprintln!("native-disasm {name}:\n{v}");
            }
        }
        let image = ctx
            .compiled_code()
            .map(|c| c.code_buffer())
            .map_or((0, 0), |b| (b.len() as u32, fnv1a(b)));
        module.clear_context(&mut ctx);
        r.map_err(|e| format!("{e:?}"))?;
        self.pending = true;
        Ok(Defined { id, built, image })
    }

    /// Makes every defined function executable.
    pub fn finalize(&mut self) -> Result<(), String> {
        if self.pending {
            let module = self.module.as_mut().ok_or("module freed")?;
            module.finalize_definitions().map_err(|e| e.to_string())?;
            self.pending = false;
        }
        Ok(())
    }

    /// The entry address of a finalized function.
    pub(crate) fn address(&self, d: &Defined) -> usize {
        self.module
            .as_ref()
            .map_or(0, |m| m.get_finalized_function(d.id) as usize)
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
    fn the_emitted_image_hash_matches_the_bytes_in_executable_memory() {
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
        m.finalize().expect("finalized");
        let (len, fnv) = a.image;
        assert!(len > 0);
        // SAFETY: `address` is the finalized function of `len` bytes, readable.
        let mem = unsafe { std::slice::from_raw_parts(m.address(&a) as *const u8, len as usize) };
        assert_eq!(
            fnv1a(mem),
            fnv,
            "no relocations: the memory is the emitted buffer"
        );
        assert_eq!(fnv1a(b"a"), 0xaf63_dc4c_8601_ec8c, "FNV-1a 64 of \"a\"");
    }

    #[test]
    fn dropping_a_module_returns_its_code_memory() {
        use std::sync::atomic::Ordering::Relaxed;
        let before = FREED.load(Relaxed);
        for _ in 0..3 {
            let mut m = NativeModule::new().unwrap();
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
            m.define(&d).unwrap();
            m.finalize().unwrap();
        }
        // other tests free modules concurrently, so at least ours
        assert!(FREED.load(Relaxed) >= before + 3);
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
