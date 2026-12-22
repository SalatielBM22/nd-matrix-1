//! Status registers that a minimal device model answers deterministically, so the poll breaker
//! (`poll.rs`, audit row A03) does not have to guess them. Every model is a pure function of the
//! word memory holds (what the firmware wrote), so it needs no clock and no store hook: a
//! transition the real chip finishes in some microseconds is finished at the next read.
//!
//! Addresses and bit numbers are those of the AM1705 data sheet (SPRS657F) and the AM17x family TRM
//! (SPRUH94D), checked by `tools/check_am17x.py` (D460). What the firmware waits for is read from its
//! own wait loops (`docs/research/arm-poll-census.md`). The answers the models give are still
//! stand-ins for hardware state.

use super::i2c::{I2C_BASE, I2C_PDIN};

/// VERIFIED: TI PSC0 base = data sheet SPRS657F table 3-2, checked by `tools/check_am17x.py`.
pub const PSC0_BASE: u32 = 0x01C1_0000;
/// VERIFIED: TI PSC1 base, same source and check as `PSC0_BASE`.
pub const PSC1_BASE: u32 = 0x01E2_7000;
/// VERIFIED: `MDSTAT0..` offset (one word per module), data sheet table 6-87, `tools/check_am17x.py`; the firmware
/// wait at `0xC0069CCC` reads `base + 0x834` = module 13, the PRUSS (table 6-88).
const MDSTAT: u32 = 0x800;
/// VERIFIED: `MDCTL0..` offset, same source and check as `MDSTAT`.
const MDCTL: u32 = 0xA00;
/// ASSUMED: span of both arrays the model answers (32 modules). PSC0 has 16 modules and PSC1 32
/// (data sheet table 6-87); the extra PSC0 words are reserved and the census shows no read of them.
const MD_END: u32 = 0x80;
/// ASSUMED: model choice. TRM SPRUH94D: `MDCTL.NEXT` is bits 2..0 and `MDSTAT.STATE` bits 5..0
/// with the same codes (0 reset, 1 sync reset, 2 disable, 3 enable); the model answers `NEXT` at
/// once, with no transition time.
const STATE_MASK: u32 = 0x1F;
/// VERIFIED: SYSCFG0 base, data sheet table 3-2, `tools/check_am17x.py`.
pub const SYSCFG0_BASE: u32 = 0x01C1_4000;
/// VERIFIED: `CFGCHIP2` address, data sheet table 4-1, `tools/check_am17x.py`.
pub const CFGCHIP2: u32 = SYSCFG0_BASE + 0x184;
/// VERIFIED: `CFGCHIP2.USB0PHYCLKGD` is bit 17 (TRM table 10-47, `tools/check_am17x.py`); the firmware spins on it
/// after powering the PHY (`0xC00646F4`). That the real PHY reports good is what a working USB
/// port implies, not measured.
pub const PHYCLKGD: u32 = 1 << 17;

/// VERIFIED: `ICPDIN` of I2C0 (`i2c::I2C_BASE + i2c::I2C_PDIN`); bit 0 is the SCL pin level, bit 1
/// SDA (TRM table 23-25, `tools/check_am17x.py`). The firmware tests both high (`0xC00602F4`) before it drives the bus.
const I2C0_PDIN: u32 = I2C_BASE + I2C_PDIN;
/// ASSUMED: both lines read high between transactions (I2C bus pull-ups; the board is not measured).
const PDIN_IDLE: u32 = 0x3;
/// VERIFIED: USB0 `CTRLR` address, data sheet USB0 register table, `tools/check_am17x.py`; the firmware sets bit 0
/// and spins until it reads 0 (`0xC0064628`).
const USB0_CTRLR: u32 = 0x01E0_0004;
/// VERIFIED: `CTRLR.RESET` is bit 0, "the USB controller will clear this bit" (TRM table 32-32,
/// `tools/check_am17x.py`). The model clears it at once.
const USB0_RESET: u32 = 1;
/// VERIFIED (address only): SPI1 `SPIBUF`, data sheet table 6-48, `tools/check_am17x.py` (TXFULL bit 29, TRM table
/// 28-22). ASSUMED (the value): the model reads 0 whatever was held, as if the DSP slave answered 0
/// (like `Hook::SpiTransfer`). Capturing the DSP's real replies would confirm it (OQ51).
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
