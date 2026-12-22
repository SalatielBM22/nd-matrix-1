//! The ARM instruction budget of one 24 kHz engine tick, derived in one place (audit row A01,
//! `docs/research/arm-tick-budget.md`, D268).
//!
//! One engine tick is one ARM timer interrupt, `1 / TIMER_HZ` s. The engine runs
//! `tick_insns` guest instructions of ARM0 per tick, then injects the interrupt. How many the
//! hardware can retire in that time is `CPU_HZ / TIMER_HZ / CPI`, so every figure below follows
//! from the two clocks the firmware itself states and one assumed cycles-per-instruction.
//!
//! | Quantity | Value | Tag |
//! |---|---|---|
//! | tick rate | 24,000 Hz = 24 MHz / `PRD34` 1,000 | VERIFIED as the firmware declares it (D460, see [`TIMER_HZ`]) |
//! | CPU clock | 456,000,000 Hz | ASSUMED: the firmware's own constant, not seen programmed (no PLL0 store in one boot of bank 0) |
//! | cycles per tick | 19,000 | ASSUMED (follows from the two rows above; the division is exact) |
//! | ceiling | 19,000 instructions per tick (CPI 1) | ASSUMED: an upper bound only if the clock is 456 MHz |
//! | legacy | 200,000 | ASSUMED, the "1 ms" harness figure of `tools/arm_steady.py` |

use std::fmt;
use std::str::FromStr;

/// ARM timer tick rate in Hz.
///
/// VERIFIED (D460): the firmware of OS v1.66 and v1.68 stores `PRD34 = 1000` (`0x01C2001C`), leaves
/// `TCR.CLKSRC12` clear (internal clock, `AUXCLK`) and writes `CFGCHIP2` with the USB PHY reference
/// taken from `AUXCLK` and declared as 24 MHz (`USB0REF_FREQ` = 2h, AM17x TRM SPRUH94D). Check:
/// `the_firmware_declares_a_24_mhz_auxclk_and_divides_it_by_1000` with `NS4_ARM_CODE_168` and
/// `NS4_ARM_SRAM_168` set, and `tools/check_am17x.py`. This is what the firmware declares; the
/// crystal on the board has not been measured.
pub const TIMER_HZ: u64 = 24_000;

/// ARM core clock in Hz as the firmware states it.
///
/// ASSUMED: the integer `456,000,000` sits in the data of both banks of OS v1.68 (found by
/// `arm-tick-census scan`) and `228,000,000`, exactly half, is the module clock the SPI divider
/// routine divides by. One boot of bank 0 stores nothing to PLL0 (`arm-tick-census run`: no store to
/// `0x01C11000..0x01C12000`) and the literal-pool scan of both banks finds only a reset-reason read
/// and the software reset (a computed base would escape that scan), so the board value is most
/// likely whatever the boot loader set. What would confirm it: the boot loader's PLL0 writes, or
/// the SPI clock on a scope.
pub const CPU_HZ: u64 = 456_000_000;

/// Core cycles of one timer tick: `CPU_HZ / TIMER_HZ` = 19,000.
///
/// ASSUMED: it inherits [`CPU_HZ`] and [`TIMER_HZ`]; the division is exact.
pub const CYCLES_PER_TICK: u64 = CPU_HZ / TIMER_HZ;

/// Instructions per tick of the legacy engine and harness budget.
///
/// ASSUMED: the figure of `tools/arm_steady.py` (`INSNS_PER_TICK`), chosen for a "1 ms" tick before
/// D130 showed the tick is 41.67 us. It is 10.5 times [`HARDWARE_TICK_INSNS`].
pub const LEGACY_TICK_INSNS: u64 = 200_000;

/// Instructions per tick at CPI 1: the most a single-issue ARM926EJ-S can retire in one tick.
///
/// ASSUMED: a ceiling only if the clock is [`CPU_HZ`] (the division is exact). A real part retires fewer (cache
/// misses, load-use stalls, branch penalties, slow device accesses), see [`tick_insns`].
pub const HARDWARE_TICK_INSNS: u64 = CYCLES_PER_TICK;

/// Instructions one tick can retire at `cpu_hz`, `tick_hz` and `cpi_milli` cycles per instruction
/// in thousandths (1000 = CPI 1). Integer arithmetic only, so the figure is the same on every host.
pub const fn tick_insns(cpu_hz: u64, tick_hz: u64, cpi_milli: u64) -> u64 {
    assert!(tick_hz > 0 && cpi_milli > 0);
    cpu_hz * 1000 / tick_hz / cpi_milli
}

/// Which budget the engine gives ARM0 per tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TickBudget {
    /// [`LEGACY_TICK_INSNS`].
    Legacy,
    /// [`HARDWARE_TICK_INSNS`].
    Hardware,
    /// Any other count, for sensitivity runs (at least 1).
    Insns(u64),
}

impl TickBudget {
    /// Guest instructions per engine tick.
    pub const fn insns(self) -> u64 {
        match self {
            Self::Legacy => LEGACY_TICK_INSNS,
            Self::Hardware => HARDWARE_TICK_INSNS,
            Self::Insns(n) => n,
        }
    }
}

impl FromStr for TickBudget {
    type Err = String;

    /// `legacy`, `hardware` or a positive integer.
    fn from_str(s: &str) -> Result<Self, String> {
        match s {
            "legacy" => Ok(Self::Legacy),
            "hardware" => Ok(Self::Hardware),
            n => match n.parse::<u64>() {
                Ok(v) if v > 0 => Ok(Self::Insns(v)),
                _ => Err(format!(
                    "bad tick budget {s:?} (legacy, hardware or a positive instruction count)"
                )),
            },
        }
    }
}

impl fmt::Display for TickBudget {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Legacy => write!(f, "legacy ({LEGACY_TICK_INSNS})"),
            Self::Hardware => write!(f, "hardware ({HARDWARE_TICK_INSNS})"),
            Self::Insns(n) => write!(f, "{n}"),
        }
    }
}

#[cfg(test)]
#[path = "tick_budget_clock_tests.rs"]
mod clock_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_hardware_figure_follows_from_the_two_clocks() {
        assert_eq!(CYCLES_PER_TICK, 19_000);
        assert_eq!(HARDWARE_TICK_INSNS, 19_000);
        assert_eq!(tick_insns(CPU_HZ, TIMER_HZ, 1000), 19_000);
        // the clocks the repository carried before: 300 MHz (12,500) and 375 MHz (15,625)
        assert_eq!(tick_insns(300_000_000, TIMER_HZ, 1000), 12_500);
        assert_eq!(tick_insns(375_000_000, TIMER_HZ, 1000), 15_625);
        // CPI 1.5 at the firmware clock
        assert_eq!(tick_insns(CPU_HZ, TIMER_HZ, 1500), 12_666);
    }

    #[test]
    fn the_legacy_budget_is_above_the_ceiling_by_the_ratio_the_audit_names() {
        assert_eq!(LEGACY_TICK_INSNS, 200_000);
        let r = LEGACY_TICK_INSNS as f64 / HARDWARE_TICK_INSNS as f64;
        assert!((r - 10.526).abs() < 0.001, "{r}");
        assert_eq!(
            LEGACY_TICK_INSNS / (TIMER_HZ / 1000),
            8_333,
            "per 1/24 of a 1 ms tick"
        );
    }

    #[test]
    fn budgets_parse_and_print() {
        assert_eq!("legacy".parse(), Ok(TickBudget::Legacy));
        assert_eq!("hardware".parse(), Ok(TickBudget::Hardware));
        assert_eq!("15625".parse(), Ok(TickBudget::Insns(15_625)));
        assert!("0".parse::<TickBudget>().is_err());
        assert!("fast".parse::<TickBudget>().is_err());
        assert!("-3".parse::<TickBudget>().is_err());
        assert_eq!(TickBudget::Legacy.insns(), 200_000);
        assert_eq!(TickBudget::Hardware.insns(), 19_000);
        assert_eq!(TickBudget::Insns(7).insns(), 7);
        assert_eq!(TickBudget::Hardware.to_string(), "hardware (19000)");
        assert_eq!(TickBudget::Insns(7).to_string(), "7");
    }
}
