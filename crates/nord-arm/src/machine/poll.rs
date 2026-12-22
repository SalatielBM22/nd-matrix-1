//! The poll breaker: what a device-window read returns when no register model owns the word
//! (audit row A03). `PollMode::Legacy` is the old global heuristic (a word read more than
//! [`POLL_LIMIT`] times by one pc is forced through [`POLL_VALUES`]); `PollMode::PerAddress` (the
//! default) forces only the boot-only words of [`ALLOW`]. The census records every device-window read per `(word, pc)` with the value memory
//! held, and every forced value, as addresses and counts only (D20, D128).

use std::collections::{BTreeMap, HashMap};

/// ASSUMED: values tried, in order, on a polled device word until a firmware wait loop exits.
pub const POLL_VALUES: [u32; 8] = [
    0xFFFF_FFFF,
    0,
    3,
    1,
    0x3F,
    0x10001,
    0x8000_0000,
    0x0F0F_0F0F,
];
/// ASSUMED: reads of one word by one pc before it counts as a wait loop (`tools/arm_emu.py`).
pub const POLL_LIMIT: u32 = 40;

/// How a device-window read that no register model owns is answered.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PollMode {
    /// Only words of the allow-list ([`ALLOW`]) can be forced, and only when the entry's phase
    /// allows it; every other word returns what memory holds.
    #[default]
    PerAddress,
    /// The old global heuristic: more than [`POLL_LIMIT`] reads by one pc force a value, in any
    /// device window word.
    Legacy,
}

/// When an allow-list entry may force a value.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum When {
    /// Only until the boot reaches the main loop (`PollBreaker::boot_done`).
    Boot,
    /// Also in steady state.
    Always,
}

/// One word range the breaker may still force, with the recorded reason (audit row A03).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AllowEntry {
    /// First word address.
    pub lo: u32,
    /// One past the last word address.
    pub hi: u32,
    pub when: When,
    /// Register name and why a model cannot answer it yet (`docs/specs/arm0-runtime.md`).
    pub reason: &'static str,
}

/// Environment variable that selects the old heuristic for a full-board boot
/// ([`Machine::prepare_system`](super::Machine::prepare_system)): `NS4_POLL_BREAKER=legacy`.
pub const MODE_ENV: &str = "NS4_POLL_BREAKER";

/// The mode a [`MODE_ENV`] value names (case does not matter), `None` for any other text.
pub fn parse_mode(v: &str) -> Option<PollMode> {
    match v.to_ascii_lowercase().as_str() {
        "legacy" => Some(PollMode::Legacy),
        "per-address" => Some(PollMode::PerAddress),
        _ => None,
    }
}

/// The mode the environment asks for, `None` when [`MODE_ENV`] is unset. An unknown value is
/// reported on stderr and ignored, so a typo does not silently keep the default.
pub fn mode_from_env() -> Option<PollMode> {
    let v = std::env::var(MODE_ENV).ok()?;
    let m = parse_mode(&v);
    if m.is_none() {
        eprintln!("{MODE_ENV}={v:?} is not `legacy` or `per-address`; keeping the default");
    }
    m
}

/// Census of one `(word, pc)` read site.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SiteCensus {
    /// Reads of the word by this pc.
    pub reads: u64,
    /// Reads whose result was forced by the breaker.
    pub fires: u64,
    /// Reads answered by a board model (panel, I2C, UART2) after the breaker: the value the
    /// firmware saw came from the model, a forced value was overwritten.
    pub owned: u64,
    /// First value memory held at a read.
    pub first: u32,
    /// Last value memory held at a read.
    pub last: u32,
    /// Distinct values memory held (counted up to 8).
    pub distinct: u8,
    seen: [u32; 8],
}

impl SiteCensus {
    fn note(&mut self, held: u32, forced: bool) {
        if self.reads == 0 {
            self.first = held;
        }
        self.reads += 1;
        self.last = held;
        self.fires += u64::from(forced);
        let n = usize::from(self.distinct);
        if n < 8 && !self.seen[..n].contains(&held) {
            self.seen[n] = held;
            self.distinct += 1;
        }
    }
}

/// Breaker state of the bus.
#[derive(Debug, Clone)]
pub struct PollBreaker {
    pub mode: PollMode,
    /// Words the breaker may force in [`PollMode::PerAddress`] (default [`ALLOW`]).
    pub allow: Vec<AllowEntry>,
    /// Forced reads per `allow` entry.
    pub entry_fires: Vec<u64>,
    /// Set once the boot reached the main loop; [`When::Boot`] entries stop forcing.
    pub boot_done: bool,
    /// Reads, in [`PollMode::PerAddress`], that the old heuristic would have forced but were left
    /// alone: a word outside the allow-list, or a boot-only entry after the boot. A wait loop
    /// stuck on such a word shows here (the proof counter of audit row A03).
    pub unlisted_waits: u64,
    counts: HashMap<(u32, u32), u32>,
    /// Per `(word, pc)` census; `None` (the default) costs nothing.
    pub census: Option<BTreeMap<(u32, u32), SiteCensus>>,
}

impl Default for PollBreaker {
    fn default() -> Self {
        Self::with_mode(PollMode::default())
    }
}

impl PollBreaker {
    pub fn with_mode(mode: PollMode) -> Self {
        Self {
            mode,
            allow: ALLOW.to_vec(),
            entry_fires: vec![0; ALLOW.len()],
            boot_done: false,
            unlisted_waits: 0,
            counts: HashMap::new(),
            census: None,
        }
    }

    /// Replace the allow-list (counters restart).
    pub fn set_allow(&mut self, allow: Vec<AllowEntry>) {
        self.entry_fires = vec![0; allow.len()];
        self.allow = allow;
    }

    /// Answer a read of device word `word` by `pc` whose memory content is `held`; `owned` says a
    /// register model answers it. Returns the value to force into memory, or `None` to leave it.
    pub fn read(&mut self, pc: u32, word: u32, held: u32, owned: bool) -> Option<u32> {
        let per_address = self.mode == PollMode::PerAddress;
        let forced = if owned && per_address {
            None
        } else {
            let n = self.counts.entry((pc, word)).or_insert(0);
            *n += 1;
            let over = *n > POLL_LIMIT;
            let value =
                POLL_VALUES[(n.saturating_sub(POLL_LIMIT) / 8) as usize % POLL_VALUES.len()];
            if !per_address {
                over.then_some(value)
            } else if !over {
                None
            } else if let Some(i) = self.allowed(word) {
                self.entry_fires[i] += 1;
                Some(value)
            } else {
                self.unlisted_waits += 1;
                None
            }
        };
        if let Some(c) = &mut self.census {
            c.entry((word, pc))
                .or_default()
                .note(held, forced.is_some());
        }
        forced
    }

    /// Index of the allow-list entry that may force `word` now.
    fn allowed(&self, word: u32) -> Option<usize> {
        self.allow.iter().position(|e| {
            (e.lo..e.hi).contains(&word) && (e.when == When::Always || !self.boot_done)
        })
    }

    /// A board model answered the read of `word` by `pc` that [`PollBreaker::read`] just saw.
    pub fn mark_owned(&mut self, word: u32, pc: u32) {
        if let Some(c) = &mut self.census {
            c.entry((word, pc)).or_default().owned += 1;
        }
    }

    /// One line for logs: forced reads per allow-list entry and the reads left alone.
    pub fn summary(&self) -> String {
        format!(
            "poll breaker {:?}: forced {:?}, would-be fires left alone {}",
            self.mode, self.entry_fires, self.unlisted_waits
        )
    }

    /// Distinct `(pc, word)` sites that crossed the poll limit.
    pub fn sites(&self) -> usize {
        self.counts.values().filter(|n| **n > POLL_LIMIT).count()
    }

    /// Start recording the census (idempotent).
    pub fn enable_census(&mut self) {
        self.census.get_or_insert_with(BTreeMap::new);
    }
}

/// ASSUMED: the allow-list of [`PollMode::PerAddress`], every word the breaker may still force.
/// Each entry is a word the firmware leaves a wait loop on only for the rotation (leave-one-out
/// run, `arm-poll-census` with `NS4_ALLOW`); the wait conditions were read from the firmware with
/// a disassembler outside the repository, so no test here can check them. A model of the real
/// device (PRU, McASP1, the GPIO pin) or the schematic would confirm and replace each entry
/// (OQ51); the register names are from the AM1705 data sheet and AM17x TRM (D460).
///
/// Every entry is boot only: the census (`docs/research/arm-poll-census.md`) shows no word of it
/// is forced after the boot reaches the main loop, in 1,900 ticks of load, idle and key events.
/// A word is here only when the firmware leaves its wait loop for no other value than the
/// rotation (`NS4_ALLOW` leave-one-out: the boot hangs or takes 2.3 times longer without it).
pub const ALLOW: &[AllowEntry] = &[
    AllowEntry {
        lo: 0x01C3_2010,
        hi: 0x01C3_2014,
        when: When::Boot,
        reason: "PRU1 data RAM byte +0x10 (AM17x PRUSS map): the boot spins until it reads 0 (0xC0063704); only the PRU program, not emulated, clears it",
    },
    AllowEntry {
        lo: 0x01C3_20A8,
        hi: 0x01C3_20AC,
        when: When::Boot,
        reason: "PRU1 data RAM byte +0xAA: 255 minus it gates a boot wait (0xC005B3AC); written by the PRU program",
    },
    AllowEntry {
        lo: 0x01D0_401C,
        hi: 0x01D0_4020,
        when: When::Boot,
        reason: "McASP1 PDIN (0x01D0401C): bit 26, the ACLKX1 pin level, sampled eight times into a byte array (0xC004EB88); without the rotation the boot takes 546 M instead of 233 M instructions",
    },
    AllowEntry {
        lo: 0x01D0_40C0,
        hi: 0x01D0_40C4,
        when: When::Boot,
        reason: "McASP1 XSTAT (0x01D040C0): the boot spins while bit 5 (XDATA) is set (0xC004EF04), nothing clears it",
    },
    AllowEntry {
        lo: 0x01E2_6048,
        hi: 0x01E2_604C,
        when: When::Boot,
        reason: "GPIO banks 2 and 3 IN_DATA (IN_DATA23): the boot waits for an input pin to reach the level an object field names (0xC006CD5C); the board signal behind the pin is unknown",
    },
];

#[cfg(test)]
mod tests {
    use super::*;

    fn legacy() -> PollBreaker {
        PollBreaker::with_mode(PollMode::Legacy)
    }

    #[test]
    fn legacy_forces_after_the_limit_and_rotates_every_eight_hits() {
        let mut p = legacy();
        let got: Vec<_> = (0..48).map(|_| p.read(4, 8, 7, false)).collect();
        assert!(got[..40].iter().all(Option::is_none));
        assert_eq!(got[40], Some(POLL_VALUES[0]));
        assert_eq!(got[46], Some(POLL_VALUES[0]));
        assert_eq!(got[47], Some(POLL_VALUES[1]));
        assert_eq!(p.sites(), 1);
    }

    #[test]
    fn census_counts_reads_fires_and_distinct_held_values() {
        let mut p = legacy();
        p.enable_census();
        for i in 0..45u32 {
            p.read(4, 8, i % 3, false);
        }
        p.read(4, 12, 9, false);
        let c = p.census.as_ref().unwrap();
        let s = &c[&(8, 4)];
        assert_eq!((s.reads, s.fires, s.first, s.distinct), (45, 5, 0, 3));
        assert_eq!(c[&(12, 4)].reads, 1);
        p.mark_owned(12, 4);
        assert_eq!(p.census.as_ref().unwrap()[&(12, 4)].owned, 1);
    }

    fn entry(when: When) -> AllowEntry {
        AllowEntry {
            lo: 0x100,
            hi: 0x104,
            when,
            reason: "test",
        }
    }

    #[test]
    fn per_address_leaves_unlisted_words_alone_and_counts_the_would_be_fires() {
        let mut p = PollBreaker::with_mode(PollMode::PerAddress);
        p.set_allow(vec![entry(When::Always)]);
        for _ in 0..50 {
            assert_eq!(p.read(4, 0x200, 5, false), None);
        }
        assert_eq!(p.unlisted_waits, 10);
        assert_eq!(p.entry_fires, [0]);
    }

    #[test]
    fn per_address_forces_a_listed_word_like_the_old_heuristic() {
        let mut p = PollBreaker::with_mode(PollMode::PerAddress);
        p.set_allow(vec![entry(When::Always)]);
        let got: Vec<_> = (0..42).map(|_| p.read(4, 0x100, 0, false)).collect();
        assert!(got[..40].iter().all(Option::is_none));
        assert_eq!(&got[40..], &[Some(POLL_VALUES[0]); 2]);
        assert_eq!((p.entry_fires[0], p.unlisted_waits), (2, 0));
    }

    #[test]
    fn a_boot_entry_stops_forcing_once_the_boot_is_done() {
        let mut p = PollBreaker::with_mode(PollMode::PerAddress);
        p.set_allow(vec![entry(When::Boot)]);
        for _ in 0..41 {
            p.read(4, 0x100, 0, false);
        }
        assert_eq!((p.entry_fires[0], p.unlisted_waits), (1, 0));
        p.boot_done = true;
        assert_eq!(p.read(4, 0x100, 0, false), None);
        assert_eq!((p.entry_fires[0], p.unlisted_waits), (1, 1));
    }

    #[test]
    fn mode_names_are_parsed_without_case_and_unknown_ones_are_refused() {
        assert_eq!(parse_mode("legacy"), Some(PollMode::Legacy));
        assert_eq!(parse_mode("Legacy"), Some(PollMode::Legacy));
        assert_eq!(parse_mode("per-address"), Some(PollMode::PerAddress));
        assert_eq!(parse_mode("nonsense"), None);
        assert_eq!(parse_mode(""), None);
    }

    #[test]
    fn every_allow_list_entry_is_boot_only_and_has_a_reason() {
        for e in ALLOW {
            assert_eq!(e.when, When::Boot, "{:#x}", e.lo);
            assert!(e.lo < e.hi && !e.reason.is_empty());
        }
        // the default breaker carries the list and one counter per entry
        let p = PollBreaker::default();
        assert_eq!(
            (p.allow.len(), p.entry_fires.len()),
            (ALLOW.len(), ALLOW.len())
        );
    }

    #[test]
    fn a_word_owned_by_a_model_is_never_counted_or_forced() {
        let mut p = PollBreaker::with_mode(PollMode::PerAddress);
        for _ in 0..100 {
            assert_eq!(p.read(4, 0x100, 0, true), None);
        }
        assert_eq!((p.sites(), p.unlisted_waits), (0, 0));
    }
}
