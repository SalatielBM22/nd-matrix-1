//! Status registers that a minimal device model answers deterministically, so the poll breaker
//! (`poll.rs`, audit row A03) does not have to guess them. Every model is a pure function of the
//! word memory holds (what the firmware wrote), so it needs no clock and no store hook: a
//! transition the real chip finishes in some microseconds is finished at the next read.
//!
//! Register layouts are the TI AM1808 / OMAP-L137 family tables (the TRM is not in the repository,
//! so the layout stays `ASSUMED`); what the firmware waits for is read from its own wait loops
//! (`docs/research/arm-poll-census.md`), which is the check of each row.

use super::i2c::{I2C_BASE, I2C_PDIN};

/// ASSUMED: TI PSC0 base (power and sleep controller), AM1808 memory map from memory. Would be
/// confirmed by the TI TRM memory map, or by the boot's own PSC accesses all landing in
/// `0x01C10000..0x01C11000` (`arm-poll-census`).
pub const PSC0_BASE: u32 = 0x01C1_0000;
/// ASSUMED: TI PSC1 base; same confirmation as `PSC0_BASE`.
pub const PSC1_BASE: u32 = 0x01E2_7000;
/// ASSUMED: module status registers `MDSTAT0..` offset (one word per module). Would be confirmed by the TRM
/// PSC register table; the firmware wait at `0xC0069CCC` reads `base + 0x834` = module 13.
const MDSTAT: u32 = 0x800;
/// ASSUMED: module control registers `MDCTL0..` offset (`NEXT` in bits 4..0). Would be confirmed by the TRM
/// PSC register table, or by the firmware writing `MDCTL13` (`+0xA34`) before that wait.
const MDCTL: u32 = 0xA00;
/// ASSUMED: end of both arrays (up to 32 modules); the TRM module count would confirm it.
const MD_END: u32 = 0x80;
/// ASSUMED: `MDCTL.NEXT` and `MDSTAT.STATE` share one encoding (0 reset, 1 sync reset, 2 disable,
/// 3 enable); state is `NEXT` after `PTCMD`. Would be confirmed by the TRM `MDSTAT` / `MDCTL` field
/// tables.
const STATE_MASK: u32 = 0x1F;
/// ASSUMED: SYSCFG0 base and `CFGCHIP2` offset (USB PHY control and status). Would be confirmed by the TRM
/// SYSCFG0 register table.
pub const SYSCFG0_BASE: u32 = 0x01C1_4000;
/// ASSUMED: address of `CFGCHIP2` (`SYSCFG0_BASE + 0x184`); same confirmation as `SYSCFG0_BASE`.
pub const CFGCHIP2: u32 = SYSCFG0_BASE + 0x184;
/// ASSUMED: `CFGCHIP2.PHYCLKGD`, "PHY clock good" status bit 17; the firmware spins on it after
/// powering the PHY (`0xC00646F4`, `tst #0x20000`; read from the firmware loop with a
/// disassembler outside the repository). Would be confirmed by the TRM `CFGCHIP2` bit table.
pub const PHYCLKGD: u32 = 1 << 17;

/// ASSUMED: `ICPDIN` of I2C0 (`i2c::I2C_BASE + i2c::I2C_PDIN`): bit 0 SDA, bit 1 SCL pin levels.
/// Between transactions both lines are pulled up; the firmware tests both high (`tst #1`,
/// `tst #2` at `0xC00602F4`) before it drives the bus. Would be confirmed by the TRM I2C `ICPDIN` table.
const I2C0_PDIN: u32 = I2C_BASE + I2C_PDIN;
const PDIN_IDLE: u32 = 0x3;
/// ASSUMED: USB0 `CTRLR` (software reset in bit 0, self clearing); the firmware sets it and spins
/// until it reads 0 (`0xC0064628`, `tst #1`, `bne`). Would be confirmed by the TRM USB0 `CTRLR` table.
const USB0_CTRLR: u32 = 0x01E0_0004;
/// ASSUMED: `USB0 CTRLR.RESET`, bit 0; same confirmation as `USB0_CTRLR`.
const USB0_RESET: u32 = 1;
/// ASSUMED: SPI1 `SPIBUF` (receive buffer, TXFULL bit 29, RXEMPTY bit 31). The model reads 0 whatever
/// was held: received data 0 (the DSP slave answers 0, like the SPI transfer stub
/// `Hook::SpiTransfer`), RXEMPTY and TXFULL clear, so the driver neither waits nor sees an empty
/// buffer. Would be confirmed by the TRM `SPIBUF` table and by capturing the DSP's real replies (OQ51).
const SPI1_SPIBUF: u32 = 0x01E1_2040;

/// The value a register model answers for a read of `word`, given the content `held` and a reader
/// of memory words; `None` when no model owns the word.
pub fn read(word: u32, held: u32, mut peek: impl FnMut(u32) -> u32) -> Option<u32> {
    for base in [PSC0_BASE, PSC1_BASE] {
        let off = word.wrapping_sub(base);
        if (MDSTAT..MDSTAT + MD_END).contains(&off) {
            // the boot waits for `MDSTAT13 & 0x3F == 3` (`0xC0069CCC`) after setting `MDCTL13.NEXT`:
            // the transition completes at once, state = the requested next state
            return Some(peek(base + MDCTL + (off - MDSTAT)) & STATE_MASK);
        }
    }
    match word {
        CFGCHIP2 => Some(held | PHYCLKGD),
        I2C0_PDIN => Some(PDIN_IDLE),
        USB0_CTRLR => Some(held & !USB0_RESET),
        SPI1_SPIBUF => Some(0),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn psc_module_state_follows_the_requested_next_state() {
        let mem = |a: u32| {
            if a == PSC0_BASE + MDCTL + 0x34 {
                0x103
            } else {
                0
            }
        };
        assert_eq!(read(PSC0_BASE + MDSTAT + 0x34, 0, mem), Some(3));
        // a module nobody configured stays in reset; the other controller has its own array
        assert_eq!(read(PSC0_BASE + MDSTAT + 0x30, 0xFF, mem), Some(0));
        assert_eq!(read(PSC1_BASE + MDSTAT + 0x34, 0, mem), Some(0));
        // the control and transition registers are plain memory
        assert_eq!(read(PSC0_BASE + 0x128, 1, mem), None);
        assert_eq!(read(PSC0_BASE + MDCTL + 0x34, 3, mem), None);
    }

    #[test]
    fn the_usb_phy_clock_is_good_without_losing_the_written_bits() {
        assert_eq!(read(CFGCHIP2, 0x800, |_| 0), Some(0x800 | PHYCLKGD));
        assert_eq!(read(CFGCHIP2 + 4, 0, |_| 0), None);
    }

    #[test]
    fn small_status_registers_answer_idle() {
        // I2C0 pins high, USB reset bit self cleared (other bits kept), SPI1 receive word 0, flags clear
        assert_eq!(read(I2C_BASE + 0x50, 0, |_| 0), Some(3));
        assert_eq!(read(USB0_CTRLR, 0x1F, |_| 0), Some(0x1E));
        assert_eq!(read(SPI1_SPIBUF, 0xFFFF_FFFF, |_| 0), Some(0));
        assert_eq!(read(SPI1_SPIBUF + 4, 5, |_| 0), None);
    }
}
