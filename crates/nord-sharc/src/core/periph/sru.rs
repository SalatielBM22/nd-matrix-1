//! Decoder of the ADSP-21489 signal-routing registers (DAI `SRU_*`, DPI `SRU2_*`) into named routes.
//!
//! The SY1SY2 and SMP images (ADSP-2148x, D17) program the DAI with the CCES `SRU(out, in)` macro: a
//! read-modify-write of one SRU register that replaces the 5, 6 or 7 bit field of one input with
//! the code of one output signal. [`decode`] turns a register value back into
//! `input <- output` pairs ("SPORT0_CLK_I <- DAI_PB03_O"), and [`label`] names the register.
//!
//! Provenance: the register addresses, field positions, output codes and reset values are
//! generated from CCES 2.12.1 (`tools/sru_table.py`, `sru_table.rs`), `ADSP-21489-sru.xml` crossed
//! with `def21489.h` and the macro header `sru21489.h`: VERIFIED (the generator fails on any
//! disagreement of register, shift, group or code). What a routing means for the board (which pin
//! carries which converter) is not in these files and stays with the research note
//! (`docs/research/sharc-sru-model.md`).
use super::sru_table::{REGS, SOURCES};
use crate::core::Core;

/// One input field of an SRU register (`lo..=hi` are bit positions).
pub struct Field {
    pub name: &'static str,
    pub lo: u8,
    pub hi: u8,
}

/// One SRU register: address, hardware reset value, which output list feeds it, its fields.
pub struct RegDef {
    pub name: &'static str,
    pub addr: u32,
    pub reset: u32,
    /// Index into the output tables (DAI groups A..F, then DPI groups A..C).
    pub source: usize,
    pub fields: &'static [Field],
}

/// The output signals a routing group can select: `(code, name)`.
pub struct Source {
    pub interface: &'static str,
    pub group: char,
    pub codes: &'static [(u8, &'static str)],
}

/// One decoded field of a register value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Route {
    /// Input signal names sharing the bits (`MISCA0_I/DAI_INT_28_I` are one field).
    pub input: String,
    pub lo: u8,
    pub hi: u8,
    /// The raw field value.
    pub code: u32,
    /// The output signal the code selects; `None` for a code the chip leaves undefined, and for
    /// the one-bit invert flags.
    pub output: Option<&'static str>,
    /// One-bit field (an invert flag): `code` is 0 or 1 and `output` is `None`.
    pub flag: bool,
}

/// The register at `addr`, if it is an SRU or SRU2 register.
pub fn reg_at(addr: u32) -> Option<&'static RegDef> {
    REGS.iter().find(|r| r.addr == addr)
}

/// The register name at `addr` (`SRU_CLK0`, `SRU2_PIN1`, ...).
pub fn label(addr: u32) -> Option<&'static str> {
    reg_at(addr).map(|r| r.name)
}

/// Every SRU register with its hardware reset value.
pub fn reset_values() -> impl Iterator<Item = (u32, u32)> {
    REGS.iter().map(|r| (r.addr, r.reset))
}

/// The name of output `code` in the group of `reg`.
fn output_name(reg: &RegDef, code: u32) -> Option<&'static str> {
    SOURCES[reg.source]
        .codes
        .iter()
        .find(|(c, _)| u32::from(*c) == code)
        .map(|(_, n)| *n)
}

/// Splits `value` of `reg` into its routes, in bit order. Fields over the same bits (the XML lists
/// `DAI_INT_28_I` next to `MISCA0_I`) are one route with a joined name.
pub fn decode(reg: &RegDef, value: u32) -> Vec<Route> {
    let mut out: Vec<Route> = Vec::new();
    for f in reg.fields {
        if let Some(r) = out.iter_mut().find(|r| (r.lo, r.hi) == (f.lo, f.hi)) {
            r.input = format!("{}/{}", r.input, f.name);
            continue;
        }
        let width = u32::from(f.hi - f.lo) + 1;
        let code = (value >> f.lo) & (u32::MAX >> (32 - width));
        let flag = width == 1;
        out.push(Route {
            input: f.name.to_string(),
            lo: f.lo,
            hi: f.hi,
            code,
            output: if flag { None } else { output_name(reg, code) },
            flag,
        });
    }
    out.sort_by_key(|r| r.lo);
    out
}

/// `input <- output` text of one route (`SPORT0_CLK_I <- DAI_PB03_O`, `INV_DAI_PB19_I = 1`).
pub fn route_text(r: &Route) -> String {
    match (r.flag, r.output) {
        (true, _) => format!("{} = {}", r.input, r.code),
        (false, Some(o)) => format!("{} <- {o}", r.input),
        (false, None) => format!("{} <- undefined code {:#x}", r.input, r.code),
    }
}

impl Core {
    /// Writes the hardware reset value of every SRU and SRU2 register into the IOP array.
    ///
    /// The `SRU(out, in)` macro reads the register and replaces one field, so the value a program
    /// leaves behind holds the reset routing of every field it never touches; an IOP array that
    /// starts at 0 would turn those fields into `DAI_PB01_O`. For the ADSP-2148x images only: on
    /// the ADSP-2157x the same addresses are something else.
    pub fn seed_sru_reset(&mut self) {
        for (addr, reset) in reset_values() {
            let _ = self.dm_write(addr, reset);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reg(name: &str) -> &'static RegDef {
        REGS.iter().find(|r| r.name == name).unwrap()
    }

    fn routes(name: &str, value: u32) -> Vec<String> {
        decode(reg(name), value).iter().map(route_text).collect()
    }

    #[test]
    fn registers_sit_at_the_def21489_addresses() {
        // VERIFIED: `def21489.h` (SRU_CLK0 0x2430, SRU_DAT0 0x2440, SRU_FS0 0x2450,
        // SRU_PIN0 0x2460, SRU_EXT_MISCA 0x2470, SRU_PBEN0 0x2478, SRU2_INPUT0 0x1C00)
        for (name, addr) in [
            ("SRU_CLK0", 0x2430),
            ("SRU_CLK5", 0x2435),
            ("SRU_DAT0", 0x2440),
            ("SRU_DAT6", 0x2446),
            ("SRU_FS0", 0x2450),
            ("SRU_FS4", 0x2454),
            ("SRU_PIN0", 0x2460),
            ("SRU_PIN4", 0x2464),
            ("SRU_EXT_MISCA", 0x2470),
            ("SRU_EXT_MISCB", 0x2471),
            ("SRU_PBEN0", 0x2478),
            ("SRU_PBEN3", 0x247B),
            ("SRU2_INPUT0", 0x1C00),
            ("SRU2_PIN0", 0x1C10),
            ("SRU2_PBEN0", 0x1C20),
        ] {
            assert_eq!(reg(name).addr, addr, "{name}");
            assert_eq!(label(addr), Some(name));
        }
        assert_eq!(REGS.len(), 41, "29 DAI registers and 12 DPI registers");
        assert_eq!(label(0x2000), None, "PMCTL is not an SRU register");
    }

    #[test]
    fn the_macro_encoding_decodes_back_to_the_named_route() {
        // `SRU(DAI_PB05_O, SPORT0_CLK_I)` writes A_DAI_PB05_O (0x04) at SPORT0_CLK_I_SHIFT 0
        assert_eq!(routes("SRU_CLK0", 0x04)[0], "SPORT0_CLK_I <- DAI_PB05_O");
        // `SRU(SPORT1_CLK_O, SPORT2_CLK_I)`: A_SPORT1_CLK_O 0x15 at shift 10 of SRU_CLK0
        assert_eq!(
            routes("SRU_CLK0", 0x15 << 10)[2],
            "SPORT2_CLK_I <- SPORT1_CLK_O"
        );
        // group D has 7 bit fields: `SRU(SPORT0_DB_O, DAI_PB10_I)` is D_SPORT0_DB_O (0x15) at bit 7
        assert_eq!(
            routes("SRU_PIN2", 0x15 << 7)[1],
            "DAI_PB10_I <- SPORT0_DB_O"
        );
        // group B: A_SPORT0_DA_O is B_SPORT0_DA_O 0x14 at shift 6 of SRU_DAT0 for SPORT0_DB_I
        assert_eq!(
            routes("SRU_DAT0", 0x14 << 6)[1],
            "SPORT0_DB_I <- SPORT0_DA_O"
        );
    }

    #[test]
    fn invert_flags_and_alias_fields_decode_as_one_bit_and_one_route() {
        let r = routes("SRU_PIN4", 1 << 28);
        assert!(r.contains(&"INV_DAI_PB19_I = 1".to_string()), "{r:?}");
        assert!(r.contains(&"INV_DAI_PB20_I = 0".to_string()), "{r:?}");
        let a = routes("SRU_EXT_MISCA", 0);
        assert_eq!(a[0], "MISCA0_I/DAI_INT_28_I <- DAI_PB01_O");
        assert_eq!(
            a.len(),
            8,
            "four alias pairs, two plain inputs, two flags: {a:?}"
        );
    }

    #[test]
    fn an_undefined_code_is_named_as_such() {
        // SRU_CLK0 holds 5 bit codes; 0x1f is DAI_HIGH, group F has no code above 0x2f
        assert_eq!(routes("SRU_CLK0", 0x1F)[0], "SPORT0_CLK_I <- DAI_HIGH");
        assert_eq!(
            routes("SRU_PBEN0", 0x3F)[0],
            "DAI_PBEN01_I <- undefined code 0x3f"
        );
    }

    #[test]
    fn every_reset_value_decodes_to_defined_signals_only() {
        // VERIFIED against the XML: the reset routing of the chip uses no undefined code
        for r in REGS {
            for route in decode(r, r.reset) {
                assert!(
                    route.flag || route.output.is_some(),
                    "{} reset {:#x}: {}",
                    r.name,
                    r.reset,
                    route_text(&route)
                );
            }
        }
    }

    #[test]
    fn fields_stay_inside_their_register_and_never_overlap_except_as_aliases() {
        for r in REGS {
            let mut used = 0u64;
            for route in decode(r, 0) {
                assert!(route.hi < 32 && route.lo <= route.hi, "{}", r.name);
                let mask = ((1u64 << (route.hi - route.lo + 1)) - 1) << route.lo;
                assert_eq!(used & mask, 0, "{}: {} overlaps", r.name, route.input);
                used |= mask;
            }
        }
    }

    #[test]
    fn seeding_writes_the_reset_values_into_the_iop_array() {
        let mut c = Core::new(&[]);
        assert_eq!(c.dm_read(0x2430), Ok(0));
        c.seed_sru_reset();
        assert_eq!(c.dm_read(0x2430), Ok(0x2526_30C2));
        assert_eq!(c.dm_read(0x1C00), Ok(0x0002_1462));
        assert_eq!(c.dm_read(0x2000), Ok(0), "other registers stay 0");
    }
}
