//! `--rwatch NODE:ADDR:LEN` and `--wwatch NODE:ADDR:LEN` of `lle_engine_run`: which instructions
//! of one DSP core load from (or store to) a DM window while the whole machine plays.
//!
//! Diagnostic only. It switches on the core's load watch (`Core::rwatch`) or store watch
//! (`Core::watch`), which keeps the core off its compiled tier, so the run is slower, and sums the
//! hits per instruction. A core has one window of each kind. Used to follow the tables the ARM
//! sends (OQ77).

use nord_lle::arm::ArmHost;
use nord_lle::engine::LleEngine;
use std::collections::BTreeMap;

/// Hits a core may log between two drains (one ARM tick).
const PER_TICK_LIMIT: usize = 1 << 20;

/// One access site: number of accesses and the lowest and highest word address it touched.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Site {
    pub hits: u64,
    pub low: u32,
    pub high: u32,
}

/// One watched window and what accessed it.
#[derive(Debug, Clone, PartialEq)]
pub struct Watch {
    pub node: String,
    pub addr: u32,
    pub len: u32,
    /// Stores are watched instead of loads.
    pub stores: bool,
    pub sites: BTreeMap<u32, Site>,
}

/// The option name of a watch kind.
fn flag(stores: bool) -> &'static str {
    if stores {
        "--wwatch"
    } else {
        "--rwatch"
    }
}

/// Parses `NODE:ADDR:LEN`, numbers decimal or `0x` hex.
pub fn parse(spec: &str, stores: bool) -> Result<Watch, String> {
    let bad = || format!("{} {spec:?}: expected NODE:ADDR:LEN", flag(stores));
    let num = |s: &str| {
        match s.strip_prefix("0x") {
            Some(h) => u32::from_str_radix(h, 16),
            None => s.parse(),
        }
        .map_err(|_| bad())
    };
    match spec.split(':').collect::<Vec<_>>().as_slice() {
        [node, addr, len] if !node.is_empty() => {
            let (addr, len) = (num(addr)?, num(len)?);
            if len == 0 || addr.checked_add(len - 1).is_none() {
                return Err(bad());
            }
            Ok(Watch {
                node: node.to_string(),
                addr,
                len,
                stores,
                sites: BTreeMap::new(),
            })
        }
        _ => Err(bad()),
    }
}

impl Watch {
    /// Folds `(pc, address)` accesses into the sites.
    pub fn record(&mut self, hits: &[(u32, u32)]) {
        for &(pc, address) in hits {
            let site = self.sites.entry(pc).or_insert(Site {
                hits: 0,
                low: address,
                high: address,
            });
            site.hits += 1;
            site.low = site.low.min(address);
            site.high = site.high.max(address);
        }
    }

    /// The report: one header line, then one line per load site.
    pub fn lines(&self) -> Vec<String> {
        let kind = if self.stores { "store" } else { "load" };
        let mut out = vec![format!(
            "{} {}:{:#x}+{}: {} {kind} sites",
            &flag(self.stores)[2..],
            self.node,
            self.addr,
            self.len,
            self.sites.len()
        )];
        out.extend(self.sites.iter().map(|(pc, s)| {
            format!(
                "  pc {pc:#x}: {} {kind}s of {:#x}..={:#x}",
                s.hits, s.low, s.high
            )
        }));
        out
    }
}

/// Turns the watches on and returns the node index of every watch.
pub fn arm<A: ArmHost>(e: &mut LleEngine<A>, watches: &[Watch]) -> Result<Vec<usize>, String> {
    let mut used = Vec::new();
    for w in watches {
        let i = e
            .node_names()
            .iter()
            .position(|n| *n == w.node)
            .ok_or(format!("{}: no node {:?}", flag(w.stores), w.node))?;
        if used.contains(&(i, w.stores)) {
            return Err(format!(
                "{}: node {:?} has one window",
                flag(w.stores),
                w.node
            ));
        }
        let core = e.bus.nodes_mut()[i].core_mut().ok_or(format!(
            "{}: node {:?} has no core",
            flag(w.stores),
            w.node
        ))?;
        core.watch_limit = PER_TICK_LIMIT;
        if w.stores {
            (core.watch, core.watch_len) = (w.addr, w.len);
        } else {
            (core.rwatch, core.rwatch_len, core.rwatch_on) = (w.addr, w.len, true);
        }
        used.push((i, w.stores));
    }
    Ok(used.into_iter().map(|(i, _)| i).collect())
}

/// Moves the hits of the last tick out of the cores.
pub fn drain<A: ArmHost>(e: &mut LleEngine<A>, idx: &[usize], watches: &mut [Watch]) {
    for (w, &i) in watches.iter_mut().zip(idx) {
        if let Some(core) = e.bus.nodes_mut()[i].core_mut() {
            if w.stores {
                let pcs = core.watch_hits.iter().map(|h| h.1);
                let hits: Vec<(u32, u32)> = pcs.zip(core.watch_addrs.iter().copied()).collect();
                w.record(&hits);
                core.watch_hits.clear();
                core.watch_addrs.clear();
            } else {
                w.record(&core.rwatch_hits);
                core.rwatch_hits.clear();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn specs_parse_and_bad_ones_are_rejected() {
        let w = parse("org2:0xB13BC:16", false).unwrap();
        assert_eq!((w.node.as_str(), w.addr, w.len), ("org2", 0xB13BC, 16));
        for bad in ["org2:1", ":1:1", "a:1:0", "a:x:1", "a:0xFFFFFFFF:2"] {
            assert!(parse(bad, false).is_err(), "{bad}");
        }
    }

    #[test]
    fn hits_are_summed_per_load_address() {
        let mut w = parse("n:0x100:16", false).unwrap();
        w.record(&[(0x20, 0x105), (0x10, 0x100), (0x20, 0x101)]);
        w.record(&[(0x20, 0x10F)]);
        assert_eq!(
            w.lines(),
            [
                "rwatch n:0x100+16: 2 load sites",
                "  pc 0x10: 1 loads of 0x100..=0x100",
                "  pc 0x20: 3 loads of 0x101..=0x10f",
            ]
        );
    }

    #[test]
    fn a_store_watch_names_itself() {
        let mut w = parse("n:0x100:16", true).unwrap();
        w.record(&[(0x10, 0x100)]);
        assert_eq!(
            w.lines(),
            [
                "wwatch n:0x100+16: 1 store sites",
                "  pc 0x10: 1 stores of 0x100..=0x100",
            ]
        );
        assert!(parse("x", true).unwrap_err().starts_with("--wwatch"));
    }
}
