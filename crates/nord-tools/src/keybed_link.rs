//! A02 experiment: the ARM-to-DSP message stream of a fixed MIDI script under the two input modes
//! (`nord_lle::keybed::InputMode`). Counts only, no clock: the result is a function of the images,
//! the script and the mode (`docs/research/keybed-link.md` s4).

use nord_arm::machine::metrics::digest_messages;
use nord_arm::machine::system::Message;
use nord_lle::arm::ArmHost;
use nord_lle::keybed::{InputMode, PacedHost};

/// Ticks before the first input: the program load of `arm-lle-bench` (800 ticks).
pub const SETTLE_TICKS: u64 = 800;
/// Total ticks of [`script`].
pub const TOTAL_TICKS: u64 = 1900;

/// `(tick, label, bytes)` of the fixed script. Every message is a separate `midi` call, as the
/// engine makes one per `LleEvent` (`nord_lle::input::apply`).
pub fn script() -> Plan {
    let s = SETTLE_TICKS;
    vec![
        (s, "note-on 60 v100", vec![0x90, 60, 100]),
        (s + 200, "note-off 60 rel 64", vec![0x80, 60, 64]),
        (s + 400, "sustain 127", vec![0xB0, 64, 127]),
        (s + 450, "sustain 64 (half)", vec![0xB0, 64, 64]),
        (s + 500, "sustain 0", vec![0xB0, 64, 0]),
        (s + 550, "sostenuto 127", vec![0xB0, 66, 127]),
        (s + 600, "soft 127", vec![0xB0, 67, 127]),
        (s + 650, "cc11 100", vec![0xB0, 11, 100]),
        (s + 700, "aftertouch 40", vec![0xD0, 40]),
        (s + 800, "note-on 64 v100", vec![0x90, 64, 100]),
        (s + 900, "note-on 64 v0 (off form)", vec![0x90, 64, 0]),
    ]
}

/// Messages of one run with the tick that produced them.
#[derive(Clone, Debug, Default)]
pub struct Trace {
    pub events: Vec<(u64, Message)>,
}

impl Trace {
    pub fn messages(&self) -> Vec<Message> {
        self.events.iter().map(|e| e.1).collect()
    }

    /// Digest of the messages in order, ticks left out.
    pub fn digest(&self) -> u64 {
        digest_messages(&self.messages())
    }

    /// Messages whose tick is in `[from, to)`.
    pub fn count_in(&self, from: u64, to: u64) -> usize {
        self.events
            .iter()
            .filter(|e| e.0 >= from && e.0 < to)
            .count()
    }
}

/// One script entry: `(tick, label, bytes)`.
pub type Plan = Vec<(u64, &'static str, Vec<u8>)>;

/// Runs `host` through [`script`] for [`TOTAL_TICKS`] ticks under `mode`.
pub fn run<A: ArmHost>(host: A, mode: InputMode) -> Result<(Trace, PacedHost<A>), String> {
    run_plan(host, mode, &script())
}

/// [`run`] with another script (an empty one gives the input-free baseline).
pub fn run_plan<A: ArmHost>(
    host: A,
    mode: InputMode,
    plan: &Plan,
) -> Result<(Trace, PacedHost<A>), String> {
    let mut h = PacedHost::new(host, mode);
    let (mut trace, mut buf) = (Trace::default(), Vec::new());
    for t in 0..TOTAL_TICKS {
        for (_, _, bytes) in plan.iter().filter(|p| p.0 == t) {
            h.midi(bytes);
        }
        h.tick()?;
        buf.clear();
        h.take_messages(&mut buf);
        trace.events.extend(buf.iter().map(|m| (t, *m)));
    }
    Ok((trace, h))
}

/// How two traces differ.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Diff {
    pub count: (usize, usize),
    /// The words, in order, are the same (ticks ignored).
    pub same_words: bool,
    /// Index of the first message that differs, when the words differ.
    pub first_difference: Option<usize>,
    /// Smallest and largest tick shift of equal messages, `b - a` (only when the words match).
    pub shift: Option<(i64, i64)>,
}

pub fn compare(a: &Trace, b: &Trace) -> Diff {
    let (ma, mb) = (a.messages(), b.messages());
    let same = ma == mb;
    let first = ma
        .iter()
        .zip(&mb)
        .position(|(x, y)| x != y)
        .or_else(|| (ma.len() != mb.len()).then(|| ma.len().min(mb.len())));
    let shift = same.then(|| {
        let d = |i: usize| b.events[i].0 as i64 - a.events[i].0 as i64;
        (0..ma.len()).fold((i64::MAX, i64::MIN), |(lo, hi), i| {
            (lo.min(d(i)), hi.max(d(i)))
        })
    });
    Diff {
        count: (ma.len(), mb.len()),
        same_words: same,
        first_difference: first,
        shift: shift.filter(|_| !ma.is_empty()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nord_lle::arm::FakeArm;

    fn msg(w: u32) -> Message {
        Message {
            path: 1,
            comm: 1,
            word1: w,
            word2: 0,
            pc: 0,
            age: 0,
        }
    }

    #[test]
    fn the_script_is_ordered_and_inside_the_run() {
        let s = script();
        assert!(s.windows(2).all(|w| w[0].0 < w[1].0));
        assert!(s.last().unwrap().0 < TOTAL_TICKS);
        assert_eq!(s[0].0, SETTLE_TICKS);
    }

    #[test]
    fn a_fake_host_sees_whole_messages_instant_and_single_bytes_paced() {
        let (_, i) = run(FakeArm::default(), InputMode::Instant).unwrap();
        assert_eq!(i.inner.midi_seen.len(), script().len());
        assert_eq!(i.inner.midi_seen[0], vec![0x90, 60, 100]);
        let (_, p) = run(FakeArm::default(), InputMode::Paced).unwrap();
        let bytes: usize = script().iter().map(|s| s.2.len()).sum();
        assert_eq!(p.inner.midi_seen.len(), bytes);
        assert!(p.inner.midi_seen.iter().all(|c| c.len() == 1));
        let flat: Vec<u8> = p.inner.midi_seen.concat();
        let want: Vec<u8> = script().into_iter().flat_map(|s| s.2).collect();
        assert_eq!(flat, want, "same bytes, same order");
    }

    #[test]
    fn an_empty_plan_sends_no_midi() {
        let (t, h) = run_plan(FakeArm::default(), InputMode::Paced, &Vec::new()).unwrap();
        assert!(h.inner.midi_seen.is_empty() && t.events.is_empty());
        assert_eq!(h.inner.ticks, TOTAL_TICKS);
    }

    #[test]
    fn compare_reports_equal_words_with_a_tick_shift() {
        let a = Trace {
            events: vec![(10, msg(1)), (20, msg(2))],
        };
        let b = Trace {
            events: vec![(18, msg(1)), (28, msg(2))],
        };
        let d = compare(&a, &b);
        assert!(d.same_words && d.first_difference.is_none());
        assert_eq!(d.shift, Some((8, 8)));
        assert_eq!(a.digest(), b.digest());
        assert_eq!(a.count_in(0, 15), 1);
    }

    #[test]
    fn compare_finds_the_first_different_message_and_a_length_change() {
        let a = Trace {
            events: vec![(1, msg(1)), (2, msg(2))],
        };
        let b = Trace {
            events: vec![(1, msg(1)), (2, msg(9))],
        };
        let d = compare(&a, &b);
        assert!(!d.same_words);
        assert_eq!((d.first_difference, d.shift), (Some(1), None));
        let c = Trace {
            events: vec![(1, msg(1))],
        };
        assert_eq!(compare(&a, &c).first_difference, Some(1));
        assert_eq!(compare(&Trace::default(), &Trace::default()).shift, None);
    }

    /// Real images are read only when `NS4_ARM_CODE`, `NS4_ARM_SRAM` and `NS4_ARM_EEPROM` name
    /// them (`docs/research/keybed-link.md` s4); without them the test returns at once.
    #[test]
    fn real_firmware_both_modes_reach_the_parser_byte_for_byte() {
        let get = |k: &str| std::env::var(k).ok();
        let (Some(c), Some(s), Some(e)) = (
            get("NS4_ARM_CODE"),
            get("NS4_ARM_SRAM"),
            get("NS4_ARM_EEPROM"),
        ) else {
            return;
        };
        // the variables are set: unreadable images are an error, not a skip
        let (code, sram) = crate::arm_bench::load_arm_images(c.as_ref(), s.as_ref()).unwrap();
        let eeprom = std::fs::read(e).unwrap();
        let mut digests = Vec::new();
        let bytes: u64 = script().iter().map(|s| s.2.len() as u64).sum();
        for mode in [InputMode::Instant, InputMode::Paced] {
            let arm = nord_lle::arm::Arm0::boot(&code, &sram, Some(&eeprom)).unwrap();
            // the driver set-up reads RBR once to clear it: count from after the boot
            let reads0 = arm.machine.bus.uart2.as_ref().unwrap().reads;
            let (trace, h) = run(arm, mode).unwrap();
            let u = h.inner.machine.bus.uart2.as_ref().unwrap();
            assert_eq!(u.reads - reads0, bytes, "{mode:?}: every byte read once");
            assert!(u.queue.is_empty());
            assert!(!trace.events.is_empty());
            digests.push(trace.digest());
        }
        // timing changes the ticks, not the words or their order
        assert_eq!(digests[0], digests[1]);
    }
}
