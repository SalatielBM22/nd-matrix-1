//! The firmware stores behind [`super::TIMER_HZ`], read from a real OS image. Returns early when
//! `NS4_ARM_CODE_168` / `NS4_ARM_SRAM_168` (or the `_166` pair) are unset: no firmware in the repo.

use super::TIMER_HZ;
use nord_arm::machine::idle::IdleStats;
use nord_arm::machine::{Machine, Stop};

const TIMER0: u32 = 0x01C2_0000;
const PRD34: u32 = TIMER0 + 0x1C;
const TCR: u32 = TIMER0 + 0x20;
const CFGCHIP2: u32 = 0x01C1_4184;
/// VERIFIED: AM17x TRM SPRUH94D, `CFGCHIP2.USB0REF_FREQ` = 2h is 24 MHz (`tools/check_am17x.py`).
const REF_24_MHZ: u32 = 2;
/// `CFGCHIP2.USB0PHYCLKMUX` (bit 11): the USB PHY reference is `PLL0_AUXCLK`.
const PHY_FROM_AUXCLK: u32 = 1 << 11;
/// `TCR.CLKSRC12` (bit 8): 0 selects the internal clock (`AUXCLK`) for the lower timer half.
const CLKSRC12: u32 = 1 << 8;

#[test]
fn the_firmware_declares_a_24_mhz_auxclk_and_divides_it_by_1000() {
    for v in ["168", "166"] {
        let read =
            |k: &str| std::env::var_os(format!("{k}_{v}")).and_then(|p| std::fs::read(p).ok());
        let (Some(code), Some(sram)) = (read("NS4_ARM_CODE"), read("NS4_ARM_SRAM")) else {
            continue;
        };
        let mut m = Machine::new();
        m.prepare_system(&code, &sram).expect("init array");
        m.bus
            .watch_registers(&[(CFGCHIP2, CFGCHIP2 + 4), (TIMER0, TIMER0 + 0x1000)]);
        let (_, _, stop) = m.boot_system(1_500_000_000, &mut IdleStats::default());
        assert_eq!(stop, Stop::StopPc, "boot of v{v}");
        let cfg = m.bus.mem.read32(CFGCHIP2);
        assert_eq!(cfg & 0xF, REF_24_MHZ, "v{v} CFGCHIP2 {cfg:#x}");
        assert_ne!(cfg & PHY_FROM_AUXCLK, 0, "v{v} CFGCHIP2 {cfg:#x}");
        let tcr = m.bus.mem.read32(TCR);
        assert_eq!(tcr & CLKSRC12, 0, "v{v} TCR {tcr:#x}");
        let period = u64::from(m.bus.mem.read32(PRD34));
        assert_eq!(24_000_000 / period, TIMER_HZ, "v{v} PRD34 {period}");
    }
}
