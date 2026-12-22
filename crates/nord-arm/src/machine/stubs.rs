//! Which of the harness stubs a run reached (audit rows A03 and A18, `docs/research/lle-assumption-audit.md`).
//!
//! A stub replaces a firmware function or instruction with a fixed answer ([`Hook`]). Whether that
//! answer can matter depends first on whether the run ever got there, so the machine counts every
//! hook hit ([`Machine::stub_hits`], a counter only: no guest state, not hashed) and this module
//! names the stubbed addresses of the resolved [`Layout`](super::layout::Layout).

use super::{Hook, Machine};

/// One installed stub of the boot set and how often it ran.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct StubRow {
    pub name: &'static str,
    pub addr: u32,
    /// `None` when the stub is not installed (`prepare_system` removes two).
    pub hook: Option<Hook>,
    pub hits: u64,
}

impl Machine {
    /// The stubs of `install_dsp_ports`, `install_boot_stubs` and `attach_board`, in that order.
    pub fn stub_report(&self) -> Vec<StubRow> {
        let l = &self.layout;
        [
            ("flow_control", l.flow_control),
            ("operator_new", l.operator_new),
            ("mmu_enable_mcr", l.mmu_enable_mcr),
            ("dsp_download", l.dsp_download),
            ("spi_download_block", l.spi_download_block),
            ("logger", l.logger),
            ("board_config_query", l.board_config_query),
            ("event_insert", l.event_insert),
            ("spi_transfer", l.spi_transfer),
            ("spi_count_check", l.spi_count_check),
            ("text_measure", l.text_measure),
            ("board_attach", l.board_attach),
        ]
        .into_iter()
        .map(|(name, addr)| StubRow {
            name,
            addr,
            hook: self.hooks.get(&addr).copied(),
            hits: self.stub_hits.get(&addr).copied().unwrap_or(0),
        })
        .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stub_counts_its_hits_and_an_absent_one_reads_as_not_installed() {
        let mut m = Machine::new();
        let at = m.layout.logger;
        m.add_hook(at, Hook::Return(0));
        let count = |m: &Machine| {
            let r = m.stub_report();
            let l = *r.iter().find(|s| s.name == "logger").unwrap();
            (l.hook, l.hits)
        };
        assert_eq!(count(&m), (Some(Hook::Return(0)), 0));
        m.cpu.r[14] = 0xC000_0100;
        assert!(m.run_hook(at));
        assert!(m.run_hook(at));
        assert_eq!(count(&m), (Some(Hook::Return(0)), 2));
        let tm = *m
            .stub_report()
            .iter()
            .find(|s| s.name == "text_measure")
            .unwrap();
        assert_eq!((tm.hook, tm.hits), (None, 0));
    }
}
