//! OWNER: W3-NINT. `impl Backend for NativeBackend`: the tier-3 backend behind `SbState::backend`.
//!
//! `new()` is `Some` only when `native::available()`; [`NativeBackend::for_evidence`] answers on
//! any host that passes the executable-memory probe (`host_runs_native`), which is how the
//! differential tests produce the evidence a target needs before it joins
//! `NATIVE_TARGET_PROVEN`. Both wrap one [`Jit`] and the compiled traces.
//!
//! * `compile` builds the IR with `codegen::build_function_report` through the static family
//!   registry and defines it in the module. It returns `None`, and the trace stays on the T2
//!   executor, when the trace does not end in an exit, when its first uop is `Unsupported` (the
//!   native trace would only leave at once, [`Lowered::is_pointless`]), when Cranelift refuses
//!   the function or when the module is full. A full module whose traces were all released
//!   (a cache flush) starts over (`Jit::free_all`): reset on overflow only, because
//!   `free_memory` leaks pages on Windows (`rt.rs`).
//! * `run` refreshes `NativeCtl` from `Mem::raw_parts` (inside `Jit::run`), calls the code and
//!   applies the exit exactly as `exec::run_sb` does: `left -= done`, `bus.pc = last_pc`. The
//!   epilogue already stored the registers, the flags, `cpu.insns` and `cpu.r[15]`. An
//!   `EXIT_GENERIC` return retires what native code counted, runs one `Cpu::step` through the
//!   `SysBus` (a fault stays in `cpu.fault`, like `GENERIC_END`) and reports
//!   `backend::EXIT_STEPPED`; the driver, not the backend, drains stale after every run. While
//!   `bus.probing` is set `run` reports `backend::EXIT_SLOW` without running anything.
//!
//! [`attach`] is the wiring of a machine: `SbConfig::native` and an available backend.

use super::abi::EXIT_GENERIC;
use super::codegen::{build_function_report, lower_uop};
use super::rt::{Jit, Native};
use super::{available, host_runs_native};
use crate::cpu::Cpu;
use crate::machine::sb::backend::{Backend, RunOut, EXIT_SLOW, EXIT_STEPPED};
use crate::machine::sb::uop::Sb;
use crate::machine::sb::SbState;
use crate::machine::SysBus;

/// Mutation site (layer L5): true only inside `mutants::with(id, ..)` of a test build.
#[cfg(test)]
#[inline(always)]
fn mutant(id: u32) -> bool {
    crate::machine::sb::mutants::is_active(id)
}

/// Mutation site: false outside a test build, so the wrong branch is dead code there.
#[cfg(not(test))]
#[inline(always)]
const fn mutant(_id: u32) -> bool {
    false
}

/// One compiled trace: the code and what the driver side of an exit needs.
struct Compiled {
    native: Native,
    /// `Exit::last_pc` per exit index: `bus.pc` after the exit (`exec::finish`).
    last_pc: Box<[u32]>,
}

/// The tier-3 backend.
pub struct NativeBackend {
    jit: Jit,
    traces: Vec<Option<Compiled>>,
    free: Vec<u32>,
    live: usize,
}

impl std::fmt::Debug for NativeBackend {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("NativeBackend")
            .field("live", &self.live)
            .field("code_bytes", &self.jit.code_bytes())
            .finish()
    }
}

impl NativeBackend {
    /// The backend, or `None` when native code cannot run here (the caller keeps T2).
    pub fn new() -> Option<Self> {
        if available() {
            Self::build()
        } else {
            None
        }
    }

    /// The backend on any host that passes the executable-memory probe, proven target or not.
    /// For the differential tests and tools that gather the evidence of a target (the product
    /// asks [`NativeBackend::new`]).
    pub fn for_evidence() -> Option<Self> {
        if host_runs_native() {
            Self::build()
        } else {
            None
        }
    }

    fn build() -> Option<Self> {
        Some(Self {
            jit: Jit::new()?,
            traces: Vec::new(),
            free: Vec::new(),
            live: 0,
        })
    }

    /// Compiled traces that were not released.
    pub fn live(&self) -> usize {
        self.live
    }

    /// Bytes of machine code defined in the current module generation.
    pub fn code_bytes(&self) -> usize {
        self.jit.code_bytes()
    }

    /// The call convention of the compiled functions (the host's C ABI), for tests that build
    /// the IR themselves.
    pub fn call_conv(&self) -> cranelift_codegen::isa::CallConv {
        self.jit.call_conv()
    }

    /// The pointer type of the host.
    pub fn ptr_type(&self) -> cranelift_codegen::ir::Type {
        self.jit.ptr_type()
    }

    /// Lower the code cap of the module (a test of the overflow path).
    pub fn set_code_cap(&mut self, bytes: usize) {
        self.jit.set_code_cap(bytes);
    }

    fn slot(&mut self, c: Compiled) -> u32 {
        self.live += 1;
        match self.free.pop() {
            Some(id) => {
                self.traces[id as usize] = Some(c);
                id
            }
            None => {
                self.traces.push(Some(c));
                self.traces.len() as u32 - 1
            }
        }
    }
}

impl Backend for NativeBackend {
    fn compile(&mut self, sb: &Sb) -> Option<u32> {
        if self.live == 0 && self.jit.is_full() {
            // the module is full and every trace was released: start a fresh one (design note 9,
            // "Code memory": reset on overflow only, `free_memory` leaks pages on Windows)
            self.jit.free_all();
            self.traces.clear();
            self.free.clear();
        }
        let (func, report) =
            build_function_report(sb, self.jit.call_conv(), self.jit.ptr_type(), lower_uop)?;
        if report.is_pointless() {
            return None;
        }
        let native = self.jit.define_native(func)?;
        let last_pc = sb.exits.iter().map(|e| e.last_pc).collect();
        Some(self.slot(Compiled { native, last_pc }))
    }

    fn release(&mut self, id: u32) {
        if let Some(slot) = self.traces.get_mut(id as usize) {
            if slot.take().is_some() {
                self.live -= 1;
                self.free.push(id);
            }
        }
    }

    fn name(&self) -> &'static str {
        "native"
    }

    fn run(&mut self, id: u32, cpu: &mut Cpu, bus: &mut SysBus, left: &mut u64) -> RunOut {
        if bus.probing && !mutant(899) {
            return RunOut {
                exit: EXIT_SLOW,
                target: 0,
            };
        }
        let t = self.traces[id as usize]
            .as_ref()
            .expect("run of a released trace");
        let before = cpu.insns;
        let limit = if mutant(898) {
            u64::MAX
        } else {
            before + *left
        };
        let out = self.jit.run(&t.native, cpu, &mut bus.mem, limit);
        *left = left.saturating_sub(cpu.insns - before);
        if out.exit == EXIT_GENERIC {
            bus.pc = cpu.r[15];
            if let Err(f) = cpu.step(bus) {
                if !mutant(897) {
                    cpu.fault = Some(f);
                }
            }
            *left = left.saturating_sub(1);
            return RunOut {
                exit: EXIT_STEPPED,
                target: cpu.r[15],
            };
        }
        if !mutant(896) {
            bus.pc = t.last_pc[out.exit as usize];
        }
        RunOut {
            exit: out.exit as u16,
            target: out.target,
        }
    }
}

/// What [`attach`] did.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Attach {
    /// `cfg.native` is off: nothing was done.
    Disabled,
    /// `cfg.native` is on but native code is unavailable here: the state keeps tier 2.
    Unavailable,
    /// The native backend is installed.
    Native,
    /// `sb.backend` was already set: left alone (its traces hold ids of that backend).
    AlreadyAttached,
}

/// Install the native backend into `sb` when `sb.cfg.native` asks for it and the host can run it
/// (`NativeBackend::new`). Where it cannot, `sb.backend` is left as it was and the driver runs
/// every trace on the T2 executor, exactly. A state that already has a backend is left alone
/// ([`Attach::AlreadyAttached`]); the cache of a state without one is flushed first, because a
/// trace of an earlier backend holds an id that means nothing (or another trace) to the new one.
pub fn attach(sb: &mut SbState) -> Attach {
    attach_with(sb, NativeBackend::new)
}

/// [`attach`] with another constructor ([`NativeBackend::for_evidence`] in the tests).
pub fn attach_with(sb: &mut SbState, make: fn() -> Option<NativeBackend>) -> Attach {
    if !sb.cfg.native {
        return Attach::Disabled;
    }
    if sb.backend.is_some() {
        return Attach::AlreadyAttached;
    }
    match make() {
        Some(b) => {
            if sb.cache.live_count() > 0 {
                sb.flush_all();
            }
            sb.backend = Some(Box::new(b));
            Attach::Native
        }
        None => Attach::Unavailable,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::machine::sb::config::SbConfig;

    #[test]
    fn there_is_a_backend_exactly_when_native_code_is_available() {
        assert_eq!(NativeBackend::new().is_some(), available());
        assert_eq!(NativeBackend::for_evidence().is_some(), host_runs_native());
    }

    #[test]
    fn attach_installs_the_backend_only_when_asked_and_possible() {
        let mut off = SbState::default();
        assert_eq!(attach(&mut off), Attach::Disabled);
        assert!(off.backend.is_none());
        let mut on = SbState {
            cfg: SbConfig {
                native: true,
                ..SbConfig::on()
            },
            ..SbState::default()
        };
        let want = if available() {
            Attach::Native
        } else {
            Attach::Unavailable
        };
        assert_eq!(attach(&mut on), want);
        assert_eq!(on.backend.is_some(), available());
        if available() {
            assert_eq!(attach(&mut on), Attach::AlreadyAttached);
            on.backend = None;
        }
        assert_eq!(attach_with(&mut on, || None), Attach::Unavailable);
        assert!(on.backend.is_none());
        let got = attach_with(&mut on, NativeBackend::for_evidence);
        assert_eq!(got == Attach::Native, host_runs_native());
        assert_eq!(
            on.backend.as_ref().is_some_and(|b| b.name() == "native"),
            host_runs_native()
        );
    }
}
