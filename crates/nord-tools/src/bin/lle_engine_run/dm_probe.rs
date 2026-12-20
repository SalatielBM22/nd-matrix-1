//! `--probe NODE:ADDR:COUNT` of `lle_engine_run`: samples a DM window of one DSP core after every
//! ARM tick and reports the largest float magnitude and the first tick it was non-zero.
//!
//! Diagnostic only (reads `dm_peek`, never writes). Used to follow a synth voice that ends in the
//! channel record of PNO core 2 instead of an audio lane (`docs/research/lle-synth-voice-path.md`).
//! The window is read once per ARM tick, so a value that lives for less than a tick (the core runs
//! about 0.9 passes per tick) can be missed: the peak is a lower bound, not the true peak.

use nord_lle::arm::ArmHost;
use nord_lle::engine::LleEngine;
use std::fmt::Write as _;

/// One watched window.
#[derive(Debug, Clone, PartialEq)]
pub struct Probe {
    pub node: String,
    pub addr: u32,
    pub count: u32,
    /// Largest `|f32|` seen over all words and ticks (0.0 for non-finite words, counted apart).
    pub peak: f32,
    pub non_finite: u64,
    /// Words `dm_peek` could not read (SDRAM); never folded into the statistics.
    pub unreadable: u64,
    pub first_tick: Option<u64>,
    /// Ticks at which at least one word was non-zero.
    pub active_ticks: u64,
    /// Words of the last sample, as raw `u32`.
    pub last: Vec<u32>,
}

/// Parses `NODE:ADDR:COUNT`, `ADDR` decimal or `0x` hex.
pub fn parse(spec: &str) -> Result<Probe, String> {
    let f: Vec<&str> = spec.split(':').collect();
    let num = |s: &str| -> Result<u32, String> {
        match s.strip_prefix("0x").or_else(|| s.strip_prefix("0X")) {
            Some(h) => u32::from_str_radix(h, 16),
            None => s.parse(),
        }
        .map_err(|e| format!("--probe {spec:?}: {e}"))
    };
    match f.as_slice() {
        [node, addr, count] if !node.is_empty() => {
            let count = num(count)?;
            if count == 0 || count > 4096 {
                return Err(format!("--probe {spec:?}: COUNT is 1..=4096"));
            }
            let addr = num(addr)?;
            if addr.checked_add(count - 1).is_none() {
                return Err(format!("--probe {spec:?}: the window overflows u32"));
            }
            Ok(Probe {
                node: node.to_string(),
                addr,
                count,
                peak: 0.0,
                non_finite: 0,
                unreadable: 0,
                first_tick: None,
                active_ticks: 0,
                last: Vec::new(),
            })
        }
        _ => Err(format!("--probe {spec:?}: expected NODE:ADDR:COUNT")),
    }
}

impl Probe {
    /// Folds one sample (`words`, as read at `tick`) into the statistics.
    pub fn record(&mut self, tick: u64, words: &[u32]) {
        let mut any = false;
        for &w in words {
            if w != 0 {
                any = true;
            }
            let f = f32::from_bits(w);
            if f.is_finite() {
                self.peak = self.peak.max(f.abs());
            } else {
                self.non_finite += 1;
            }
        }
        if any {
            self.first_tick.get_or_insert(tick);
            self.active_ticks += 1;
        }
        self.last = words.to_vec();
    }

    /// Like [`Probe::record`] for a window read with `dm_peek`: words that could not be read
    /// (`None`, e.g. SDRAM) are counted in `unreadable` and kept out of every statistic, so
    /// they never show up as measured zeros.
    pub fn record_peeked(&mut self, tick: u64, peeked: &[Option<u32>]) {
        let words: Vec<u32> = peeked.iter().flatten().copied().collect();
        self.unreadable += (peeked.len() - words.len()) as u64;
        self.record(tick, &words);
    }

    pub fn line(&self) -> String {
        let mut s = format!(
            "probe {}:{:#x}+{}: peak {:.6}, first non-zero tick {}, active ticks {}, non-finite {}",
            self.node,
            self.addr,
            self.count,
            self.peak,
            self.first_tick.map_or("-".to_string(), |t| t.to_string()),
            self.active_ticks,
            self.non_finite
        );
        if self.unreadable > 0 {
            let _ = write!(s, ", unreadable words {}", self.unreadable);
        }
        let n = self.last.len().min(8);
        if n > 0 {
            let _ = write!(s, ", last [");
            for (i, w) in self.last[..n].iter().enumerate() {
                let _ = write!(s, "{}{w:08x}", if i > 0 { " " } else { "" });
            }
            s.push(']');
        }
        s
    }
}

/// Node index of every probe (error when a node name is unknown or has no core).
pub fn resolve<A: ArmHost>(e: &LleEngine<A>, probes: &[Probe]) -> Result<Vec<usize>, String> {
    probes
        .iter()
        .map(|p| {
            e.node_names()
                .iter()
                .position(|n| *n == p.node)
                .ok_or(format!(
                    "--probe: no node {:?} (have {:?})",
                    p.node,
                    e.node_names()
                ))
        })
        .collect()
}

/// Reads every probe window after tick `tick`.
pub fn sample<A: ArmHost>(e: &mut LleEngine<A>, idx: &[usize], probes: &mut [Probe], tick: u64) {
    for (p, &i) in probes.iter_mut().zip(idx) {
        if let Some(core) = e.bus.nodes_mut()[i].core_mut() {
            let peeked: Vec<Option<u32>> = (0..p.count).map(|k| core.dm_peek(p.addr + k)).collect();
            p.record_peeked(tick, &peeked);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_spec_parses_in_hex_and_decimal_and_rejects_bad_ones() {
        let p = parse("pno2:0xC1F89:8").unwrap();
        assert_eq!((p.node.as_str(), p.addr, p.count), ("pno2", 0xC1F89, 8));
        assert_eq!(parse("fx1:100:2").unwrap().addr, 100);
        for bad in ["pno2:1", ":1:2", "a:b:c", "a:1:0", "a:1:5000", "a:1:2:3"] {
            assert!(parse(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn a_window_that_overflows_u32_is_rejected() {
        assert!(parse("pno2:0xFFFFFFFF:2").is_err());
        assert!(parse("pno2:0xFFFFFFFF:1").is_ok());
    }

    #[test]
    fn unreadable_words_are_reported_and_not_measured_as_zeros() {
        let mut p = parse("pno2:0x100:3").unwrap();
        p.record_peeked(7, &[None, None, None]);
        assert_eq!((p.unreadable, p.first_tick, p.active_ticks), (3, None, 0));
        assert!(p.last.is_empty());
        p.record_peeked(8, &[Some(1.5f32.to_bits()), None, Some(0)]);
        assert_eq!((p.unreadable, p.peak, p.first_tick), (4, 1.5, Some(8)));
        assert_eq!(p.last.len(), 2);
        assert!(p.line().contains("unreadable words 4"), "{}", p.line());
    }

    #[test]
    fn the_peak_first_tick_and_activity_come_from_the_samples() {
        let mut p = parse("n:0:2").unwrap();
        p.record(1, &[0, 0]);
        assert_eq!((p.peak, p.first_tick, p.active_ticks), (0.0, None, 0));
        p.record(2, &[(-0.5f32).to_bits(), 0]);
        p.record(3, &[0, 0.25f32.to_bits()]);
        p.record(4, &[f32::NAN.to_bits(), 0]);
        assert_eq!(p.peak, 0.5);
        assert_eq!(
            (p.first_tick, p.active_ticks, p.non_finite),
            (Some(2), 3, 1)
        );
        assert!(p.line().contains("peak 0.500000"));
        assert!(p.line().contains("first non-zero tick 2"));
    }
}
