//! Opt-in serial pacing of the ARM0 input bytes (audit row A02, decision D271).
//!
//! The firmware has one receive UART, UART2, set up as 31250 baud 8N1 (`docs/research/keybed-link.md`
//! s2). [`InputMode::Instant`] (the default, what `arm-lle-bench` always did) queues every byte of
//! a message at once and raises one receive interrupt for all of them. [`InputMode::Paced`] delivers
//! one byte per byte time of the line, each with its own interrupt, as the 16550 with a one byte
//! trigger level does. The schedule is integer arithmetic on the engine tick count, so it is
//! deterministic and never reads a clock.

use crate::arm::{ArmHost, ArmTierStats};
use crate::tiers::ArmTier;
use nord_arm::machine::system::Message;
use nord_core::lle_io::PanelEvent;
use std::collections::VecDeque;

/// VERIFIED: UART2 divisor `0x1C8` = 456 (DLL `0xC8`, DLH `1`; stores at `0xC0067840` /
/// `0xC006784C`, `python -I tools/arm_keybed_link.py`). 16x oversampling is the TI default (MDR is
/// not written by the firmware).
pub const UART_DIVISOR: u64 = 456;
/// ASSUMED: UART clock = PLL0 SYSCLK2 = 228 MHz (half of the 456 MHz ARM speed grade). Nothing in
/// the image fixes it; the exact MIDI rate it gives is the only evidence. Settles it: a scope on
/// the MIDI line or the PLL0 multiplier readback (`docs/research/keybed-link.md` A1, OQ52).
pub const UART_CLOCK_HZ: u64 = 228_000_000;
/// ASSUMED (derived from the two items above): 31250 baud.
pub const UART_BAUD: u64 = UART_CLOCK_HZ / (16 * UART_DIVISOR);
/// VERIFIED: line control `3` (8 data bits, no parity, 1 stop bit) at `0xC0067874`, plus the start
/// bit: 10 bit times per byte; `FCR` 7 gives a receive trigger of 1 byte, so one interrupt per
/// byte (`tools/arm_keybed_link.py`).
pub const BITS_PER_BYTE: u64 = 10;
/// ASSUMED: ARM timer ticks per second (24 MHz input, audit row A05; `clock.rs`).
pub const TICK_HZ: u64 = 24_000;

/// Credit one byte costs, in units of `1 / (TICK_HZ * UART_BAUD)` seconds per tick: a tick adds
/// `UART_BAUD`, a byte takes `TICK_HZ * BITS_PER_BYTE`, i.e. 7.68 ticks per byte.
const BYTE_COST: u64 = TICK_HZ * BITS_PER_BYTE;

/// How [`PacedHost`] hands MIDI bytes to the ARM.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum InputMode {
    /// All bytes of a message at once, one interrupt (the original path).
    #[default]
    Instant,
    /// One byte per 7.68 ticks (31250 baud), one interrupt per byte.
    Paced,
}

impl InputMode {
    /// `instant` or `paced`; `None` for anything else.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "instant" => Some(Self::Instant),
            "paced" => Some(Self::Paced),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Self::Instant => "instant",
            Self::Paced => "paced",
        }
    }
}

/// The receive line: bytes waiting to be shifted in, one per [`BYTE_COST`] of credit.
#[derive(Clone, Debug, Default)]
pub struct UartPacer {
    queue: VecDeque<u8>,
    credit: u64,
    /// Bytes handed out so far.
    pub delivered: u64,
}

impl UartPacer {
    pub fn push(&mut self, bytes: &[u8]) {
        self.queue.extend(bytes);
    }

    pub fn pending(&self) -> usize {
        self.queue.len()
    }

    /// One tick of line time: the byte that completed during it, if any. An idle line keeps no
    /// credit, so the first byte of a burst completes after one full byte time.
    pub fn step(&mut self) -> Option<u8> {
        if self.queue.is_empty() {
            self.credit = 0;
            return None;
        }
        self.credit += UART_BAUD;
        if self.credit < BYTE_COST {
            return None;
        }
        self.credit -= BYTE_COST;
        self.delivered += 1;
        self.queue.pop_front()
    }
}

/// An [`ArmHost`] that applies an [`InputMode`] to the MIDI bytes and forwards everything else.
pub struct PacedHost<A: ArmHost> {
    pub inner: A,
    pub mode: InputMode,
    pub pacer: UartPacer,
}

impl<A: ArmHost> PacedHost<A> {
    pub fn new(inner: A, mode: InputMode) -> Self {
        Self {
            inner,
            mode,
            pacer: UartPacer::default(),
        }
    }
}

impl<A: ArmHost> ArmHost for PacedHost<A> {
    fn bind_piano(
        &mut self,
        npno: &[u8],
        entry: u32,
        layer: crate::sound_bind::PianoLayer,
        select_arg: u32,
        dsp_ready: bool,
    ) -> Result<String, String> {
        self.inner
            .bind_piano(npno, entry, layer, select_arg, dsp_ready)
    }
    fn tick(&mut self) -> Result<(), String> {
        if let Some(b) = self.pacer.step() {
            self.inner.midi(&[b]);
        }
        self.inner.tick()
    }

    fn take_messages(&mut self, out: &mut Vec<Message>) {
        self.inner.take_messages(out);
    }

    fn midi(&mut self, bytes: &[u8]) {
        match self.mode {
            InputMode::Instant => self.inner.midi(bytes),
            InputMode::Paced => self.pacer.push(bytes),
        }
    }

    fn panel(&mut self, e: PanelEvent) -> bool {
        self.inner.panel(e)
    }

    /// The inner hash, with the bytes still on the line and the line credit mixed in so two runs
    /// that differ only in what has not been delivered yet do not look identical.
    fn state_hash(&self) -> u64 {
        let line = (self.pacer.pending() as u64) << 32 ^ self.pacer.credit;
        self.inner.state_hash() ^ line.wrapping_mul(0x9E37_79B9_7F4A_7C15)
    }

    fn insns(&self) -> u64 {
        self.inner.insns()
    }

    fn set_tier(&mut self, tier: ArmTier) -> Result<(), String> {
        self.inner.set_tier(tier)
    }

    fn tier(&self) -> ArmTier {
        self.inner.tier()
    }

    fn tier_stats(&self) -> Option<ArmTierStats> {
        self.inner.tier_stats()
    }
    fn peek32(&mut self, addr: u32) -> Option<u32> {
        self.inner.peek32(addr)
    }
    fn feed_return(&mut self, chip: u32, core: u32, dm: u32, word: u32) -> bool {
        self.inner.feed_return(chip, core, dm, word)
    }
    fn call_count(&mut self, addr: u32, install: bool) -> Option<(u64, [u32; 4])> {
        self.inner.call_count(addr, install)
    }
    fn machine_dbg(&mut self) -> Option<&mut nord_arm::machine::Machine> {
        self.inner.machine_dbg()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::arm::FakeArm;

    fn run(mode: InputMode, ticks: usize, bytes: &[u8]) -> PacedHost<FakeArm> {
        let mut h = PacedHost::new(FakeArm::default(), mode);
        h.midi(bytes);
        for _ in 0..ticks {
            h.tick().unwrap();
        }
        h
    }

    #[test]
    fn instant_mode_forwards_the_whole_message_at_once() {
        let h = run(InputMode::Instant, 0, &[0x90, 60, 100]);
        assert_eq!(h.inner.midi_seen, vec![vec![0x90, 60, 100]]);
    }

    #[test]
    fn paced_mode_delivers_one_byte_per_7_68_ticks() {
        let mut h = PacedHost::new(FakeArm::default(), InputMode::Paced);
        h.midi(&[0x90, 60, 100]);
        let mut at = Vec::new();
        for t in 0..30u64 {
            let before = h.inner.midi_seen.len();
            h.tick().unwrap();
            if h.inner.midi_seen.len() > before {
                at.push(t);
            }
        }
        // credit 31250 per tick, 240000 per byte: 8th, 16th, 24th tick (index 7, 15, 23)
        assert_eq!(at, vec![7, 15, 23]);
        assert_eq!(
            h.inner.midi_seen,
            vec![vec![0x90], vec![60], vec![100]],
            "one interrupt-sized chunk per byte"
        );
        assert_eq!(h.pacer.delivered, 3);
        assert_eq!(h.pacer.pending(), 0);
    }

    #[test]
    fn delivered_bytes_follow_the_cumulative_credit_at_every_tick() {
        let mut p = UartPacer::default();
        p.push(&vec![0x55; 40_000]);
        // literals on purpose (31,250 credit per tick, 240,000 per byte): after t busy ticks
        // exactly floor(t * 31250 / 240000) bytes are out, so a different baud shows at some tick
        let mut n: u64 = 0;
        for t in 1..=240_000u64 {
            n += u64::from(p.step().is_some());
            assert_eq!(n, t * 31_250 / 240_000, "tick {t}");
        }
        assert_eq!(n, 31_250);
    }

    #[test]
    fn an_idle_line_keeps_no_credit() {
        let mut p = UartPacer::default();
        for _ in 0..100 {
            assert_eq!(p.step(), None);
        }
        // three bytes leave 30,000 of credit (3 * 7.68 ticks); the line then goes idle
        p.push(&[1, 2, 3]);
        assert_eq!((0..24).filter(|_| p.step().is_some()).count(), 3);
        assert_eq!(p.step(), None);
        p.push(&[4]);
        // with the leftover kept, the byte would complete at index 6
        let first = (0..20).position(|_| p.step().is_some());
        assert_eq!(first, Some(7));
    }

    #[test]
    fn the_state_hash_sees_bytes_still_on_the_line() {
        let mut a = PacedHost::new(FakeArm::default(), InputMode::Paced);
        let b = PacedHost::new(FakeArm::default(), InputMode::Paced);
        assert_eq!(a.state_hash(), b.state_hash());
        a.midi(&[0x90]);
        assert_ne!(a.state_hash(), b.state_hash());
    }

    #[test]
    fn the_baud_follows_from_the_divisor_and_the_clock() {
        assert_eq!(UART_BAUD, 31_250);
        assert_eq!(UART_BAUD * 16 * UART_DIVISOR, UART_CLOCK_HZ);
    }

    #[test]
    fn modes_parse_and_default_is_the_old_path() {
        assert_eq!(InputMode::default(), InputMode::Instant);
        assert_eq!(InputMode::parse("paced"), Some(InputMode::Paced));
        assert_eq!(InputMode::parse("instant"), Some(InputMode::Instant));
        assert_eq!(InputMode::parse("fast"), None);
        assert_eq!(InputMode::Paced.name(), "paced");
    }

    #[test]
    fn everything_but_midi_is_forwarded() {
        let mut h = PacedHost::new(FakeArm::default(), InputMode::Paced);
        h.tick().unwrap();
        assert_eq!(h.insns(), 1);
        assert!(!h.panel(PanelEvent::Key {
            id: 1,
            pressed: true
        }));
        h.set_tier(ArmTier::Superblock).unwrap();
        assert_eq!(h.tier(), ArmTier::Superblock);
        let mut out = Vec::new();
        h.take_messages(&mut out);
        assert!(out.is_empty() && h.tier_stats().is_none() && h.state_hash() == 0);
    }
}
