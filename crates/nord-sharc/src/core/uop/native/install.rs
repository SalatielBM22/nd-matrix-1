//! Compiling the blocks of an armed engine to native code.
//!
//! OWNER: W4-NSVC. [`Core::uop_native_install`] runs after `enable_uop` (and again after
//! `uop_maintain` for the blocks it added): every live block that has no native slot is emitted
//! (call-threaded plus the inline families `UopConfig::families` turns on), the module is
//! finalized once, and each function is entered into the `NativeTable` with the identity of its
//! block. A block the emitter refuses, or that finds the table full, keeps `native == NONE` and
//! runs in Tier 1: the engine is exact whatever the install did. The wiring into
//! `Core::enable_uop` is [`Core::enable_uop_native`] (one call, `drive/` is owned by another
//! package); `lean_pass_uop` and the pass scheduler arm through `arm_for`, which needs the same
//! one-line call to reach it.
//!
//! The decode of the instruction behind each `UF_FIN` uop (next pc, loop kind) is read here, once,
//! with `decode_at`, the call the dispatch loop makes on every execution: code that changes drops
//! the block (`code_hash`), so the two constants cannot go stale.
use super::block::BlockDesc;
use super::cache::{BlockInfo, NativeStats, NativeTable, UopMode};
use super::emit::EmitCfg;
use super::jit::{Defined, NativeModule};
use crate::core::uop::config::{UopBuildReport, UopConfig, UopError};
use crate::core::uop::hot::UopHot;
use crate::core::uop::lower::decode::decode_at;
use crate::core::uop::types::{NONE, UF_FIN};
use crate::core::Core;
use crate::visa::Kind;

/// What one install did.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct NativeReport {
    /// Live blocks without a native slot when the install started.
    pub candidates: u32,
    /// Blocks now running native code.
    pub installed: u32,
    /// Blocks the emitter refused (they stay in Tier 1).
    pub refused: u32,
    /// Blocks that found the table full.
    pub table_full: u32,
    /// Uops of the installed blocks emitted inline, and those emitted as calls.
    pub inline_uops: u32,
    pub call_uops: u32,
    /// The first reason a block was refused (an emitter or Cranelift error), for diagnostics.
    pub first_error: Option<String>,
}

impl Core {
    /// [`Core::enable_uop`] followed by [`Core::uop_native_install`]. `cfg.native` must be set.
    pub fn enable_uop_native(
        &mut self,
        cfg: UopConfig,
        ranges: &[(u32, u32)],
    ) -> Result<(UopBuildReport, NativeReport), UopError> {
        let r = self.enable_uop(cfg, ranges)?;
        Ok((r, self.uop_native_install()))
    }

    /// Emits native code for every block of the engine that has none. A no-op while the engine
    /// is off or `UopConfig::native` is not set.
    pub fn uop_native_install(&mut self) -> NativeReport {
        let mut report = NativeReport::default();
        let cfg = self.uop_run.cfg.clone();
        if !cfg.native || !self.uop_run.active {
            return report;
        }
        let Some(mut hot) = self.uop.take() else {
            return report;
        };
        self.install_into(
            &mut hot,
            EmitCfg {
                families: cfg.families,
            },
            &mut report,
        );
        self.uop = Some(hot);
        report
    }

    /// The counters of the native tier (zero while nothing is installed).
    pub fn uop_native_stats(&self) -> NativeStats {
        self.uop
            .as_deref()
            .and_then(|h| h.native.as_deref())
            .map(NativeTable::stats)
            .unwrap_or_default()
    }

    /// Zeroes the counters of the native tier.
    pub fn uop_native_reset_stats(&mut self) {
        if let Some(t) = self.uop.as_deref().and_then(|h| h.native.as_deref()) {
            t.reset_stats();
        }
    }

    fn install_into(&mut self, hot: &mut UopHot, cfg: EmitCfg, report: &mut NativeReport) {
        let UopHot {
            blocks,
            arena,
            handlers,
            native,
            ..
        } = hot;
        let table = native.get_or_insert_with(|| Box::new(NativeTable::new()));
        if table.module.is_none() {
            table.module = NativeModule::new().ok();
        }
        let ids: Vec<usize> = (0..blocks.len())
            .filter(|&k| blocks[k].len != 0 && blocks[k].native == NONE && !blocks[k].poisoned)
            .collect();
        report.candidates = ids.len() as u32;
        let mut defined: Vec<(usize, Defined)> = Vec::new();
        for &k in &ids {
            let b = &blocks[k];
            let span = b.first as usize..(b.first + b.len) as usize;
            let uops = &arena[span];
            let fin: Vec<(u32, bool)> = uops
                .iter()
                .map(|u| {
                    if u.flags & UF_FIN == 0 {
                        return (0, false);
                    }
                    let c = decode_at(self, u.pc);
                    (c.next_pc, c.insn.kind == Kind::T12a)
                })
                .collect();
            let d = BlockDesc {
                uops,
                cum: &b.cum,
                need: b.steps,
                fin: &fin,
                handlers,
                cfg,
            };
            match table.module.as_mut().map(|m| m.define(&d)) {
                Some(Ok(def)) => defined.push((k, def)),
                other => {
                    report.refused += 1;
                    if let Some(Err(e)) = other {
                        report.first_error.get_or_insert(e);
                    }
                }
            }
        }
        let Some(module) = table.module.as_mut() else {
            report.refused = report.candidates;
            report
                .first_error
                .get_or_insert("no Cranelift module".into());
            return;
        };
        if let Err(e) = module.finalize() {
            report.refused += defined.len() as u32;
            report.first_error.get_or_insert(e);
            return;
        }
        let entries: Vec<(usize, usize, Defined)> = defined
            .into_iter()
            .map(|(k, def)| (k, module.address(&def), def))
            .collect();
        for (k, addr, def) in entries {
            let b = &blocks[k];
            let (mut inl, mut hel) = (
                vec![0u32; def.built.modes.len() + 1],
                vec![0u32; def.built.modes.len() + 1],
            );
            for (j, m) in def.built.modes.iter().enumerate() {
                inl[j + 1] = inl[j] + u32::from(*m != UopMode::Call);
                hel[j + 1] = hel[j] + def.built.helpers[j];
            }
            let (n_inline, n_call) = (
                inl[inl.len() - 1],
                def.built.modes.len() as u32 - inl[inl.len() - 1],
            );
            let info = BlockInfo {
                pc: b.pc,
                len: b.len,
                code_hash: b.code_hash,
                inline_prefix: inl.into(),
                helper_prefix: hel.into(),
                full_runs: Default::default(),
                image: def.image,
            };
            match table.install_block(addr, info) {
                Some(slot) => {
                    blocks[k].native = slot;
                    report.installed += 1;
                    report.inline_uops += n_inline;
                    report.call_uops += n_call;
                }
                None => report.table_full += 1,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::support::{core_with, CODE};

    fn cfg(families: u32) -> UopConfig {
        UopConfig {
            native: true,
            families,
            ..UopConfig::default()
        }
    }

    #[test]
    fn install_without_the_native_flag_or_the_engine_does_nothing() {
        let mut c = core_with(&[0x0001; 4]);
        assert_eq!(c.uop_native_install(), NativeReport::default());
        c.enable_uop(UopConfig::default(), &[(CODE, CODE + 4)])
            .unwrap();
        assert_eq!(c.uop_native_install(), NativeReport::default());
        assert_eq!(c.uop_native_stats(), NativeStats::default());
    }

    #[test]
    fn every_block_of_a_nop_range_gets_a_slot_and_installing_twice_adds_none() {
        let mut c = core_with(&[0x0001; 6]);
        let (build, nat) = c.enable_uop_native(cfg(0), &[(CODE, CODE + 6)]).unwrap();
        assert!(build.blocks >= 1);
        assert_eq!(nat.candidates, build.blocks, "every block, both PEy modes");
        assert_eq!(
            (nat.installed, nat.refused, nat.table_full),
            (nat.candidates, 0, 0)
        );
        assert_eq!(nat.inline_uops, 0, "no family is on");
        assert_eq!(
            c.uop_native_install(),
            NativeReport::default(),
            "nothing left to install"
        );
    }
}
