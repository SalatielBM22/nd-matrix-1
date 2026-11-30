//! Replay of the SRU register writes a firmware made, as named route changes.
//!
//! The census (`AccessLog`) keeps every write to an SRU or SRU2 register in order. The CCES
//! `SRU(out, in)` macro is a read-modify-write of one register, so each firmware write changes one
//! field (or a few, when the compiler merges macros): [`replay`] diffs every write against the
//! register's previous value and names the changed fields with [`super::sru::decode`]. [`report`]
//! prints the events, the routing the registers end in and the fields the firmware never changed
//! from the chip's reset routing.
//!
//! Provenance: the decoding is VERIFIED (see [`super::sru`]). Whether a replay starts from the
//! hardware reset value (`Core::seed_sru_reset`) or from 0 depends on how the run was made and is
//! stated by [`Start`]: with `Zero` an untouched field decodes as `DAI_PB01_O` (code 0).
use super::sru::{decode, label, reg_at, route_text, Route};
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// The value a register holds before the firmware's first write.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Start {
    /// The hardware reset value of the register (the core was seeded with it).
    Reset,
    /// 0 (the model's plain IOP array).
    Zero,
}

/// One write: which register, the value before and after, and the fields it changed.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Event {
    pub pc: u32,
    pub addr: u32,
    pub old: u32,
    pub new: u32,
    /// `(input, old route text, new route text)` of every changed field.
    pub changes: Vec<(String, String, String)>,
}

fn initial(addr: u32, start: Start) -> u32 {
    match (start, reg_at(addr)) {
        (Start::Reset, Some(r)) => r.reset,
        _ => 0,
    }
}

fn target(r: &Route) -> String {
    match (r.flag, r.output) {
        (true, _) => r.code.to_string(),
        (false, Some(o)) => o.to_string(),
        (false, None) => format!("undefined {:#x}", r.code),
    }
}

/// The events of `writes` (`(address, value, pc)` in order). Writes to a non SRU address are skipped.
pub fn replay(writes: &[(u32, u32, u32)], start: Start) -> Vec<Event> {
    let mut cur: BTreeMap<u32, u32> = BTreeMap::new();
    let mut out = Vec::new();
    for &(addr, new, pc) in writes {
        let Some(reg) = reg_at(addr) else { continue };
        let old = *cur.get(&addr).unwrap_or(&initial(addr, start));
        let (a, b) = (decode(reg, old), decode(reg, new));
        let changes = a
            .iter()
            .zip(&b)
            .filter(|(x, y)| x.code != y.code)
            .map(|(x, y)| (y.input.clone(), target(x), target(y)))
            .collect();
        cur.insert(addr, new);
        out.push(Event {
            pc,
            addr,
            old,
            new,
            changes,
        });
    }
    out
}

/// The final value of every register the firmware wrote, in address order.
pub fn final_values(writes: &[(u32, u32, u32)]) -> BTreeMap<u32, u32> {
    let mut m = BTreeMap::new();
    for &(a, v, _) in writes {
        if reg_at(a).is_some() {
            m.insert(a, v);
        }
    }
    m
}

/// The writes as CSV `seq,pc,register,address,value` (values and counts only, D128).
pub fn csv(writes: &[(u32, u32, u32)]) -> String {
    let mut out = String::from("seq,pc,register,address,value\n");
    for (k, &(addr, value, pc)) in writes.iter().enumerate() {
        let _ = writeln!(
            out,
            "{},0x{pc:06x},{},0x{addr:04x},0x{value:08x}",
            k + 1,
            label(addr).unwrap_or("?")
        );
    }
    out
}

/// Text report: events, then the routes each written register ends in with the fields that differ
/// from the start value marked `*`.
pub fn report(writes: &[(u32, u32, u32)], start: Start) -> String {
    let events = replay(writes, start);
    let mut out = String::new();
    let _ = writeln!(
        out,
        "sru: {} writes to {} registers, start value {}",
        events.len(),
        final_values(writes).len(),
        match start {
            Start::Reset => "hardware reset",
            Start::Zero => "0 (fields never written decode as code 0)",
        }
    );
    let changed = events.iter().filter(|e| !e.changes.is_empty()).count();
    let _ = writeln!(
        out,
        "sru: {changed} writes change a field, {} do not",
        events.len() - changed
    );
    out.push_str("\nwrites in order (pc, register, field: from -> to):\n");
    for e in &events {
        let name = label(e.addr).unwrap_or("?");
        if e.changes.is_empty() {
            let _ = writeln!(
                out,
                "  pc 0x{:06x} {name:<14} no field changes (value {:#010x})",
                e.pc, e.new
            );
        }
        for (input, from, to) in &e.changes {
            let _ = writeln!(
                out,
                "  pc 0x{:06x} {name:<14} {input}: {from} -> {to}",
                e.pc
            );
        }
    }
    out.push_str("\nfinal routing (* = differs from the start value):\n");
    for (addr, value) in final_values(writes) {
        let Some(reg) = reg_at(addr) else { continue };
        let _ = writeln!(out, "  {} (0x{addr:04x}) = {value:#010x}", reg.name);
        let base = decode(reg, initial(addr, start));
        for (r, b) in decode(reg, value).iter().zip(&base) {
            let mark = if r.code != b.code { '*' } else { ' ' };
            let _ = writeln!(out, "   {mark} {}", route_text(r));
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    // SRU_CLK0 (0x2430) reset 0x252630C2: SPORT0_CLK_I <- code 2 (DAI_PB03_O)
    const CLK0: u32 = 0x2430;

    #[test]
    fn a_write_that_changes_one_field_names_the_old_and_new_route() {
        // the macro SRU(DAI_PB05_O, SPORT0_CLK_I): replaces bits 4..0 with 0x04
        let new = (0x2526_30C2 & !0x1F) | 0x04;
        let ev = replay(&[(CLK0, new, 0x1C_0000)], Start::Reset);
        assert_eq!(ev.len(), 1);
        assert_eq!(ev[0].old, 0x2526_30C2);
        assert_eq!(
            ev[0].changes,
            vec![(
                "SPORT0_CLK_I".to_string(),
                "DAI_PB03_O".into(),
                "DAI_PB05_O".into()
            )]
        );
    }

    #[test]
    fn a_rewrite_of_the_same_value_changes_nothing_and_a_second_write_diffs_the_first() {
        let first = 0x2526_30C2u32 ^ 0x1F;
        let ev = replay(
            &[(CLK0, 0x2526_30C2, 1), (CLK0, first, 2), (CLK0, first, 3)],
            Start::Reset,
        );
        assert!(ev[0].changes.is_empty() && ev[2].changes.is_empty());
        assert_eq!(ev[1].changes.len(), 1);
        assert_eq!(ev[1].old, 0x2526_30C2);
        assert_eq!(ev[2].old, first);
    }

    #[test]
    fn the_start_value_decides_what_an_untouched_field_decodes_as() {
        let w = [(CLK0, 0x0000_0004u32, 5u32)];
        let from_zero = replay(&w, Start::Zero);
        assert_eq!(
            from_zero[0].changes.len(),
            1,
            "bits 0..4 changed from 0 to 4"
        );
        let from_reset = replay(&w, Start::Reset);
        assert!(
            from_reset[0].changes.len() > 1,
            "every field with a reset routing changed"
        );
    }

    #[test]
    fn other_addresses_are_ignored_and_the_report_lists_events_and_final_routes() {
        let w = [(0x2000u32, 1u32, 1u32), (CLK0, 0x2526_30C4, 7)];
        assert_eq!(replay(&w, Start::Reset).len(), 1);
        let t = report(&w, Start::Reset);
        assert!(
            t.contains("1 writes to 1 registers, start value hardware reset"),
            "{t}"
        );
        assert!(t.contains("pc 0x000007 SRU_CLK0"), "{t}");
        assert!(t.contains("SPORT0_CLK_I: DAI_PB03_O -> DAI_PB05_O"), "{t}");
        assert!(t.contains("* SPORT0_CLK_I <- DAI_PB05_O"), "{t}");
        assert!(
            t.contains("  SPORT1_CLK_I <-"),
            "unchanged fields carry no mark: {t}"
        );
        assert!(report(&[], Start::Zero).contains("0 writes to 0 registers"));
    }

    #[test]
    fn the_csv_lists_every_write_with_its_register_name() {
        let c = csv(&[(CLK0, 0x2526_30C4, 0x1C_0000), (0x1C10, 7, 0x1C_0001)]);
        let rows: Vec<&str> = c.lines().collect();
        assert_eq!(rows[0], "seq,pc,register,address,value");
        assert_eq!(rows[1], "1,0x1c0000,SRU_CLK0,0x2430,0x252630c4");
        assert_eq!(rows[2], "2,0x1c0001,SRU2_PIN0,0x1c10,0x00000007");
    }

    #[test]
    fn a_seeded_core_with_the_log_on_replays_a_macro_style_write() {
        use crate::core::Core;
        let mut c = Core::new(&[]);
        c.seed_sru_reset();
        c.enable_access_log();
        // the SRU(DAI_PB05_O, SPORT0_CLK_I) macro: read, mask, or, write
        let v = c.dm_read(CLK0).unwrap();
        c.dm_write(CLK0, (v & !0x1F) | 0x04).unwrap();
        let w = c.access_log().unwrap().sru_writes().to_vec();
        assert_eq!(w.len(), 1, "the seeding itself is not in the log");
        let ev = replay(&w, Start::Reset);
        assert_eq!(ev[0].changes[0].2, "DAI_PB05_O");
        assert_eq!(ev[0].old, 0x2526_30C2);
    }

    #[test]
    fn the_log_collects_only_sru_writes_in_order() {
        let mut l = super::super::AccessLog::default();
        l.write(0x2000, 1, 1);
        l.write(0x2430, 2, 2);
        l.write(0x1C10, 3, 3);
        l.read(0x2431, 0, 4);
        assert_eq!(l.sru_writes(), &[(0x2430, 2, 2), (0x1C10, 3, 3)]);
    }
}
