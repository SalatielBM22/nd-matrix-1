//! Clock facts of the ARM0 firmware for `arm-tick-census` (audit row A01): which clock integers
//! and peripheral bases an image holds (`scan`), and which clock, divider and timer registers a
//! boot really stores to (`report`, fed by `nord_arm::machine::regtrace::RegTrace`).
//!
//! Register names follow the TI AM1808 TRM, which the AM1705 shares for these blocks (ASSUMED, as in
//! `nord-arm` `sysbus.rs`); the report prints hex offsets for everything it cannot name.

use nord_arm::machine::regtrace::RegTrace;
use std::fmt::Write as _;

/// Load address of `bank0_CODE.bin` and `bank1_CODE.bin`.
pub const CODE_BASE: u32 = 0xC000_0000;

/// Size of every watched register window.
pub const WINDOW_LEN: u32 = 0x1000;

/// `(name, base)` of the register windows the census watches.
pub const WINDOWS: [(&str, u32); 12] = [
    ("PSC0", 0x01C1_0000),
    ("PLL0", 0x01C1_1000),
    ("SYSCFG0", 0x01C1_4000),
    ("Timer0", 0x01C2_0000),
    ("I2C0", 0x01C2_2000),
    ("SPI0", 0x01C4_1000),
    ("UART0", 0x01C4_2000),
    ("UART1", 0x01D0_C000),
    ("UART2", 0x01D0_D000),
    ("SPI1", 0x01E1_2000),
    ("PLL1", 0x01E1_A000),
    ("PSC1", 0x01E2_7000),
];

/// The `[lo, hi)` pairs of [`WINDOWS`].
pub fn watch_windows() -> Vec<(u32, u32)> {
    WINDOWS.iter().map(|(_, b)| (*b, *b + WINDOW_LEN)).collect()
}

/// Clock integers looked up in an image: the ones the firmware holds and the ones this repository
/// assumed at some point (to show they are absent).
pub const CLOCK_INTS: [(&str, u32); 8] = [
    ("24 MHz", 24_000_000),
    ("100 MHz", 100_000_000),
    ("150 MHz", 150_000_000),
    ("200 MHz", 200_000_000),
    ("228 MHz", 228_000_000),
    ("300 MHz", 300_000_000),
    ("375 MHz", 375_000_000),
    ("456 MHz", 456_000_000),
];

/// Addresses (`base + offset`) of every aligned little-endian word of `code` equal to `word`.
pub fn find_word(code: &[u8], base: u32, word: u32) -> Vec<u32> {
    code.as_chunks::<4>()
        .0
        .iter()
        .enumerate()
        .filter(|(_, c)| u32::from_le_bytes(**c) == word)
        .map(|(i, _)| base + 4 * i as u32)
        .collect()
}

/// The `scan` report: every clock integer and every peripheral base literal found in `code`.
pub fn scan_report(code: &[u8]) -> String {
    let mut s = String::new();
    let hex = |v: &[u32]| {
        v.iter()
            .map(|a| format!("{a:#010x}"))
            .collect::<Vec<_>>()
            .join(" ")
    };
    let _ = writeln!(s, "image {} bytes at {CODE_BASE:#x}", code.len());
    for (name, v) in CLOCK_INTS {
        let at = find_word(code, CODE_BASE, v);
        let _ = writeln!(s, "word {name} ({v}): {} at {}", at.len(), hex(&at));
    }
    for (name, base) in WINDOWS {
        let at = find_word(code, CODE_BASE, base);
        let _ = writeln!(
            s,
            "base {name} ({base:#010x}): {} at {}",
            at.len(),
            hex(&at)
        );
    }
    s
}

/// Name of the register at `off` of window `name`, or its hex offset.
pub fn reg_name(name: &str, off: u32) -> String {
    let known = match (name, off) {
        ("PLL0" | "PLL1", 0xE4) => "RSTYPE",
        ("PLL0" | "PLL1", 0xE8) => "RSCTRL",
        ("PLL0" | "PLL1", 0x100) => "PLLCTL",
        ("PLL0" | "PLL1", 0x110) => "PLLM",
        ("PLL0" | "PLL1", 0x114) => "PREDIV",
        ("PLL0" | "PLL1", 0x118) => "PLLDIV1",
        ("PLL0" | "PLL1", 0x11C) => "PLLDIV2",
        ("PLL0" | "PLL1", 0x120) => "PLLDIV3",
        ("PLL0" | "PLL1", 0x128) => "POSTDIV",
        ("PLL0" | "PLL1", 0x138) => "PLLCMD",
        ("Timer0", 0x10) => "TIM12",
        ("Timer0", 0x14) => "TIM34",
        ("Timer0", 0x18) => "PRD12",
        ("Timer0", 0x1C) => "PRD34",
        ("Timer0", 0x20) => "TCR",
        ("Timer0", 0x24) => "TGCR",
        ("UART0" | "UART1" | "UART2", 0x0) => "THR/DLL",
        ("UART0" | "UART1" | "UART2", 0x4) => "IER/DLH",
        ("UART0" | "UART1" | "UART2", 0x8) => "FCR",
        ("UART0" | "UART1" | "UART2", 0xC) => "LCR",
        ("SPI0" | "SPI1", 0x50) => "SPIFMT0",
        ("SPI0" | "SPI1", 0x54) => "SPIFMT1",
        ("I2C0", 0xC) => "ICCLKL",
        ("I2C0", 0x10) => "ICCLKH",
        ("I2C0", 0x30) => "ICPSC",
        _ => "",
    };
    if known.is_empty() {
        format!("+{off:#05x}")
    } else {
        format!("{known}(+{off:#x})")
    }
}

/// Offsets worth printing for a window; `None` prints every store.
fn relevant(name: &str) -> Option<&'static [u32]> {
    match name {
        "UART0" | "UART1" | "UART2" => Some(&[0x0, 0x4, 0xC]),
        "SPI0" | "SPI1" => Some(&[0x50, 0x54, 0x58, 0x5C]),
        "I2C0" => Some(&[0xC, 0x10, 0x30]),
        _ => None,
    }
}

/// Lines printed per window before `... n more`.
const LINE_CAP: usize = 40;

/// The `run` clock report: stores per window and the clock-relevant stores in detail.
pub fn report(t: &RegTrace) -> String {
    let mut s = String::new();
    for (name, base) in WINDOWS {
        let (lo, hi) = (base, base + WINDOW_LEN);
        let _ = writeln!(
            s,
            "window {name} ({base:#010x}): {} stores, {} distinct",
            t.count_in(lo, hi),
            t.stores.range((lo, 0, 0)..(hi, 0, 0)).count()
        );
        let keep = relevant(name);
        let rows: Vec<_> = t
            .stores
            .range((lo, 0, 0)..(hi, 0, 0))
            .filter(|((a, _, _), _)| keep.is_none_or(|k| k.contains(&(a - base))))
            .collect();
        for ((a, pc, v), n) in rows.iter().take(LINE_CAP) {
            let _ = writeln!(
                s,
                "  {:<14} pc {pc:#010x} value {v:#010x} x{n}",
                reg_name(name, a - base)
            );
        }
        if rows.len() > LINE_CAP {
            let _ = writeln!(s, "  ... {} more", rows.len() - LINE_CAP);
        }
    }
    if t.dropped > 0 {
        let _ = writeln!(s, "dropped {} stores (trace cap)", t.dropped);
    }
    s
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_word_returns_the_load_address_of_each_aligned_hit() {
        let mut code = vec![0u8; 16];
        code[4..8].copy_from_slice(&456_000_000u32.to_le_bytes());
        code[12..16].copy_from_slice(&456_000_000u32.to_le_bytes());
        // an unaligned copy is not a word of the image
        let mut odd = vec![0u8; 9];
        odd[1..5].copy_from_slice(&456_000_000u32.to_le_bytes());
        assert_eq!(
            find_word(&code, CODE_BASE, 456_000_000),
            [0xC000_0004, 0xC000_000C]
        );
        assert!(find_word(&odd, CODE_BASE, 456_000_000).is_empty());
    }

    #[test]
    fn the_scan_names_every_clock_integer_and_base() {
        let mut code = vec![0u8; 8];
        code[0..4].copy_from_slice(&24_000_000u32.to_le_bytes());
        code[4..8].copy_from_slice(&0x01C1_1000u32.to_le_bytes());
        let r = scan_report(&code);
        assert!(r.contains("word 24 MHz (24000000): 1 at 0xc0000000"), "{r}");
        assert!(r.contains("base PLL0 (0x01c11000): 1 at 0xc0000004"), "{r}");
        assert!(r.contains("word 456 MHz (456000000): 0 at"), "{r}");
        assert_eq!(r.lines().count(), 1 + CLOCK_INTS.len() + WINDOWS.len());
    }

    #[test]
    fn windows_are_distinct_and_do_not_overlap() {
        let w = watch_windows();
        assert_eq!(w.len(), WINDOWS.len());
        for (i, a) in w.iter().enumerate() {
            for b in &w[i + 1..] {
                assert!(a.1 <= b.0 || b.1 <= a.0, "{a:x?} overlaps {b:x?}");
            }
        }
    }

    #[test]
    fn register_names_cover_the_timer_and_fall_back_to_the_offset() {
        assert_eq!(reg_name("Timer0", 0x1C), "PRD34(+0x1c)");
        assert_eq!(reg_name("PLL0", 0xE8), "RSCTRL(+0xe8)");
        assert_eq!(reg_name("PLL0", 0x7F0), "+0x7f0");
    }

    #[test]
    fn the_report_lists_clock_stores_only_for_the_chatty_windows() {
        let mut t = RegTrace {
            windows: watch_windows(),
            ..Default::default()
        };
        t.record(0x01C2_001C, 0xC005_0298, 0x3E8); // PRD34
        t.record(0x01D0_D000, 0xC006_7000, 0xC8); // DLL
        t.record(0x01D0_D010, 0xC006_7004, 0x1); // MCR: counted, not listed
        let r = report(&t);
        assert!(
            r.contains("window Timer0 (0x01c20000): 1 stores, 1 distinct"),
            "{r}"
        );
        assert!(
            r.contains("PRD34(+0x1c)") && r.contains("pc 0xc0050298 value 0x000003e8 x1"),
            "{r}"
        );
        assert!(
            r.contains("window UART2 (0x01d0d000): 2 stores, 2 distinct"),
            "{r}"
        );
        assert!(r.contains("THR/DLL(+0x0)"), "{r}");
        assert!(!r.contains("+0x010"), "MCR is counted but not listed: {r}");
        assert!(r.contains("window PLL0 (0x01c11000): 0 stores"), "{r}");
    }
}
