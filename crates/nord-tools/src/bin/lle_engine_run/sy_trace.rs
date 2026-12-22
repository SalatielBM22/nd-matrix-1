//! `--trace-sy-store ADDR:LEN` of `lle_engine_run`: an opt-in store watch of the SY core's data
//! memory, default off (`docs/research/lle-flash-reads.md` s3b).
//!
//! The core's watch ([`nord_sharc::core::Core::watch`]) records every `dm_write` into the window
//! as `(core step, pc, value)` and the address. `dm_write` is the one entry for the core's own
//! stores, for the peripheral DMA (`periph/glue.rs`, `CoreBus::write32`) and for host writes, so a
//! hit names the **core pc at the time**, not the kind of writer. The report therefore pairs it
//! with a before/after peek of the window, and the ARM message count of the same run says whether
//! the host wrote it. One window per option, because the core has one watch range: the pitch entry
//! window and the step word need two runs; only the first window is armed and the rest are ignored.

use nord_lle::arm::ArmHost;
use nord_lle::engine::LleEngine;
use std::collections::BTreeMap;
use std::fmt::Write as _;

/// Hits kept; the core stops recording there and the report says it was a sample.
pub const WATCH_LIMIT: usize = 1 << 20;

/// One watched window of SY data memory words.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Window {
    pub addr: u32,
    pub len: u32,
}

/// Parses `ADDR:LEN` (`ADDR` decimal or `0x` hex like `--probe`, `LEN` decimal).
pub fn parse(spec: &str) -> Result<Window, String> {
    let bad = |e: String| format!("--trace-sy-store {spec:?}: {e}");
    let (a, l) = spec
        .split_once(':')
        .ok_or_else(|| bad("want ADDR:LEN".into()))?;
    let addr = match a.strip_prefix("0x").or_else(|| a.strip_prefix("0X")) {
        Some(h) => u32::from_str_radix(h, 16),
        None => a.parse(),
    }
    .map_err(|e| bad(e.to_string()))?;
    let len: u32 = l
        .parse()
        .map_err(|e: std::num::ParseIntError| bad(e.to_string()))?;
    if len == 0 {
        return Err(bad("LEN must be at least 1".into()));
    }
    if addr.checked_add(len).is_none() {
        return Err(bad("ADDR + LEN runs past the 32 bit address space".into()));
    }
    Ok(Window { addr, len })
}

/// A trace armed on the SY node.
pub struct Armed {
    node: usize,
    window: Window,
    before: Vec<Option<u32>>,
}

/// Arms the first window on the SY node; the others are ignored (the core has one watch range).
pub fn arm<A: ArmHost>(e: &mut LleEngine<A>, windows: &[Window]) -> Result<Option<Armed>, String> {
    let Some(&window) = windows.first() else {
        return Ok(None);
    };
    let node = e
        .node_names()
        .iter()
        .position(|n| n == "sy")
        .ok_or("--trace-sy-store requires an SY image")?;
    let core = e.bus.nodes_mut()[node]
        .core_mut()
        .ok_or("--trace-sy-store: SY node has no core")?;
    core.watch = window.addr;
    core.watch_len = window.len;
    core.watch_limit = WATCH_LIMIT;
    let before = (0..window.len)
        .map(|k| core.dm_peek(window.addr + k))
        .collect();
    Ok(Some(Armed {
        node,
        window,
        before,
    }))
}

/// `pc` to `(hits, distinct addresses, first value)` of the stores in `hits`.
fn by_pc(
    hits: &[(u64, u32, u32)],
    addrs: &[u32],
) -> BTreeMap<u32, (usize, std::collections::BTreeSet<u32>, u32)> {
    let mut m: BTreeMap<u32, (usize, std::collections::BTreeSet<u32>, u32)> = BTreeMap::new();
    for (&(_, pc, v), &a) in hits.iter().zip(addrs) {
        let e = m.entry(pc).or_insert((0, Default::default(), v));
        e.0 += 1;
        e.1.insert(a);
    }
    m
}

/// The addresses of one pc: the first eight, then a count of the rest.
fn span(set: &std::collections::BTreeSet<u32>) -> String {
    let mut s = set
        .iter()
        .take(8)
        .map(|a| format!("{a:#x}"))
        .collect::<Vec<_>>()
        .join(" ");
    if set.len() > 8 {
        let _ = write!(s, " and {} more", set.len() - 8);
    }
    s
}

/// `(words that differ, non-zero words at the end, words not readable)` of two snapshots; a word
/// that `dm_peek` could not read (outside the modelled SRAM) is counted apart, never as zero.
fn compare(before: &[Option<u32>], after: &[Option<u32>]) -> (usize, usize, usize) {
    let unreadable = after.iter().filter(|v| v.is_none()).count();
    let changed = before
        .iter()
        .zip(after)
        .filter(|(b, a)| b.is_some() && a.is_some() && b != a)
        .count();
    let nonzero = after
        .iter()
        .filter(|v| matches!(v, Some(x) if *x != 0))
        .count();
    (changed, nonzero, unreadable)
}

/// Appends the report to `out`.
pub fn report<A: ArmHost>(e: &mut LleEngine<A>, armed: &Armed, out: &mut String) {
    let w = armed.window;
    let core = e.bus.nodes_mut()[armed.node]
        .core_mut()
        .expect("checked by arm");
    let (hits, addrs) = (core.watch_hits.clone(), core.watch_addrs.clone());
    let after: Vec<Option<u32>> = (0..w.len).map(|k| core.dm_peek(w.addr + k)).collect();
    let (changed, nonzero, unreadable) = compare(&armed.before, &after);
    let _ = writeln!(
        out,
        "SY store watch DM({:#x}..{:#x}): {} writes recorded{}, {changed} words differ from the start of the run, {nonzero} non-zero at the end{}",
        w.addr,
        w.addr + w.len,
        hits.len(),
        if hits.len() >= WATCH_LIMIT {
            " (limit reached: a sample, not a count)"
        } else {
            ""
        },
        if unreadable == 0 {
            String::new()
        } else {
            format!(" ({unreadable} words are outside the modelled SRAM: not compared, the writes below still count)")
        }
    );
    for (pc, (n, set, first)) in by_pc(&hits, &addrs).iter().take(32) {
        let _ = writeln!(
            out,
            "  core pc {pc:#x}: {n} writes to {} addresses ({}), first value {first:#x}",
            set.len(),
            span(set)
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unreadable_word_is_counted_apart_and_never_as_zero() {
        let before = [Some(0), None, Some(5)];
        let after = [Some(1), None, Some(5)];
        assert_eq!(compare(&before, &after), (1, 2, 1));
    }

    #[test]
    fn the_addresses_of_a_pc_are_listed_and_long_sets_are_cut() {
        assert_eq!(span(&[0x10, 0x2].into()), "0x2 0x10");
        assert!(span(&(0..10).collect()).ends_with("0x7 and 2 more"));
    }

    #[test]
    fn a_window_that_runs_past_the_address_space_is_rejected() {
        assert!(parse("0xfffffff0:32").is_err());
        assert!(parse("0xfffffff0:15").is_ok());
    }

    #[test]
    fn a_window_is_hex_address_and_decimal_length() {
        assert_eq!(
            parse("0x9354a:160"),
            Ok(Window {
                addr: 0x9354A,
                len: 160
            })
        );
        assert_eq!(
            parse("599370:1"),
            Ok(Window {
                addr: 599_370,
                len: 1
            })
        );
        assert!(parse("0x9354a").is_err());
        assert!(parse("zz:1").is_err());
        assert!(parse("0x9354a:0").is_err());
        assert!(parse("0x9354a:x").is_err());
    }

    #[test]
    fn writes_group_by_pc_with_distinct_addresses_and_the_first_value() {
        let hits = [(1, 0x10, 7), (2, 0x10, 8), (3, 0x20, 9)];
        let addrs = [0x100, 0x101, 0x100];
        let m = by_pc(&hits, &addrs);
        assert_eq!(m[&0x10].0, 2);
        assert_eq!(m[&0x10].1.len(), 2);
        assert_eq!(m[&0x10].2, 7);
        assert_eq!(m[&0x20].0, 1);
    }
}
