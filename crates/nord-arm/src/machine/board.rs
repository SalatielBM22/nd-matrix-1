//! Board-model answers to a device-window read (panel, I2C, UART2, `regs.rs`).

use super::i2c::{I2C_BASE, I2C_END};
use super::panel::{CS2_BASE, CS2_END, PANEL_STATUS};
use super::poll::PollMode;
use super::sysbus::SysBus;

impl SysBus {
    /// Board models that overwrite the polled word (they run after the poll breaker and win).
    /// True when a model answered this read.
    pub(super) fn board_read(&mut self, addr: u32) -> bool {
        let base = addr & !3;
        let mut owned = false;
        if let Some(k) = &self.panel {
            if (CS2_BASE..CS2_END).contains(&addr) && PANEL_STATUS.contains(&base) {
                let b = k.block(self.pc, base);
                self.mem.write32(base, u32::from_le_bytes(b));
                owned = true;
            }
        }
        if let Some(bus) = &mut self.i2c {
            if (I2C_BASE..I2C_END).contains(&addr) {
                if let Some(v) = bus.read(base - I2C_BASE) {
                    self.mem.write32(base, v);
                    owned = true;
                }
            }
        }
        if let Some(u) = &mut self.uart2 {
            if let Some(v) = u.read(addr) {
                self.mem.write32(base, v);
                owned = true;
            }
        }
        // register models that need no state (PSC module state, PHY clock good); the legacy
        // mode keeps the old answers so its message stream stays reproducible
        if self.poll.mode == PollMode::PerAddress && self.mem.is_mapped(base) {
            let held = self.mem.read32(base);
            let mem = &mut self.mem;
            let peek = |a: u32| if mem.is_mapped(a) { mem.read32(a) } else { 0 };
            if let Some(v) = super::regs::read(base, held, peek) {
                self.mem.write32(base, v);
                owned = true;
            }
        }
        owned
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn no_model_owns_a_plain_word_and_regs_models_are_per_address_only() {
        let mut b = SysBus::new();
        b.mem.map(0x01C1_4000, 0x1000);
        assert!(!b.board_read(0x01C1_4004));
        assert!(b.board_read(0x01C1_4184));
        assert_eq!(b.mem.read32(0x01C1_4184), 1 << 17);
        b.poll.mode = PollMode::Legacy;
        b.mem.write32(0x01C1_4184, 0);
        assert!(!b.board_read(0x01C1_4184));
    }

    /// Real v1.66 images (`NS4_ARM_CODE_166`, `NS4_ARM_SRAM_166`: paths of `bank0_CODE.bin`,
    /// `bank0_SRAM.bin`; erased EEPROM): the boot reaches the main loop in both poll modes, and in
    /// per-address mode only allow-list words were forced. Returns early when unset.
    #[test]
    fn the_real_boot_reaches_the_main_loop_in_both_poll_modes() {
        use super::super::idle::IdleStats;
        use super::super::poll::{PollBreaker, ALLOW};
        use super::super::{Machine, Stop};
        let read = |v: &str| std::env::var_os(v).and_then(|p| std::fs::read(p).ok());
        let (Some(code), Some(sram)) = (read("NS4_ARM_CODE_166"), read("NS4_ARM_SRAM_166")) else {
            return;
        };
        for mode in [PollMode::Legacy, PollMode::PerAddress] {
            let mut m = Machine::new();
            m.prepare_system(&code, &sram).unwrap();
            m.bus.poll = PollBreaker::with_mode(mode);
            let (_, _, stop) = m.boot_system(1_500_000_000, &mut IdleStats::default());
            assert_eq!(stop, Stop::StopPc, "{mode:?}");
            if mode == PollMode::PerAddress {
                assert!(m.bus.poll.boot_done);
                let fired = m.bus.poll.entry_fires.iter().filter(|n| **n > 0).count();
                assert!(fired <= ALLOW.len());
                assert_eq!(m.bus.poll_hits, m.bus.poll.entry_fires.iter().sum::<u64>());
            }
        }
    }
}
