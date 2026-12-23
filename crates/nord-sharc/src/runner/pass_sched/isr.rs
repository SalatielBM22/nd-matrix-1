//! The interrupt-driven chips (SY1SY2, SMP) as a job type of the pass scheduler (bean `ns4-lle4`,
//! `docs/specs/lle-engine.md`).
//!
//! The ORG, PNO and FX images run one pass from a poll loop: a mailbox write or a Core1 interrupt
//! starts it and the core stops at its poll pc. SY1SY2 and SMP have no poll loop: their work is
//! the audio interrupt (vector 17) behind a command-FIFO reset interrupt (vector 13)
//! (`docs/research/sy-smp-audio.md` s2, s3). An [`IsrDrive`] makes one such chip a
//! [`PassJob`](super::PassJob): ARM messages go into the [`SyModel`] queue, one pass is the chip's
//! audio interrupts (`sy_rate`: SY 1, SMP 2), and the frames the model taps are folded into
//! [`IsrStats`], so a benchmark run carries the output proof (finite, non-silent, digest) along
//! with the latency.
//!
//! Provenance. An SY interrupt renders two output frames (VERIFIED, `sy-pitch-sport3.md` s6), an
//! SMP interrupt one (`sy-smp-audio.md` s3). A pass is `audio_clock::FRAMES_PER_PASS` = 2 frames
//! (VERIFIED for PNO core 1, `audio-clock.md`; ASSUMED that SY1SY2 and SMP run for the same pass
//! period). The step counts of an ISR are not in `sy-smp-audio.md` (it gives the ISR's structure,
//! not its length): they are measured by `lle_sharc_bench` and recorded in
//! `docs/research/sharc-lle-realtime.md`.
use super::super::live_presets::Preset;
use super::super::live_sy::SyModel;
use super::super::msg::Msg;
use super::super::sy_rate::{sy_isrs, SMP_ISRS_PER_PASS};
use crate::core::Core;

/// What the frames of the ISR passes held: counters and a digest of every tapped word.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct IsrStats {
    /// Passes run (a failed pass counts).
    pub passes: u64,
    /// Stereo frames tapped.
    pub frames: u64,
    /// Frames with a left or right word that is not `+0.0` or `-0.0`.
    pub nonzero_frames: u64,
    /// Tapped words that are NaN or infinite.
    pub non_finite: u64,
    /// Largest `|sample|` of the finite words.
    pub peak: f32,
    /// Word-wise FNV-1a (64 bit) over every tapped word in order: equal digests on two runs are
    /// bit-identical output.
    pub digest: u64,
}

/// VERIFIED: the standard FNV-1a 64 offset basis, checked by `fnv_matches_the_published_vector`
/// (the known value of the empty input and of `"a"` over bytes).
const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
/// VERIFIED: the standard FNV-1a 64 prime, same test. The digest folds whole 32-bit words
/// instead of bytes (EMPIRICAL choice: one multiply per sample word, no claim beyond equality
/// of two runs).
const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

impl Default for IsrStats {
    fn default() -> Self {
        Self {
            passes: 0,
            frames: 0,
            nonzero_frames: 0,
            non_finite: 0,
            peak: 0.0,
            digest: FNV_OFFSET,
        }
    }
}

impl IsrStats {
    /// Folds one tapped frame (float bits `[left, right]`) into the counters.
    fn frame(&mut self, f: [u32; 2]) {
        self.frames += 1;
        let mut nonzero = false;
        for w in f {
            self.digest = (self.digest ^ u64::from(w)).wrapping_mul(FNV_PRIME);
            let x = f32::from_bits(w);
            if !x.is_finite() {
                self.non_finite += 1;
            } else {
                self.peak = self.peak.max(x.abs());
            }
            nonzero |= x != 0.0;
        }
        self.nonzero_frames += u64::from(nonzero);
    }

    /// The chip made sound: a non-zero frame and no non-finite word.
    pub fn is_audible(&self) -> bool {
        self.nonzero_frames > 0 && self.non_finite == 0
    }
}

/// An SY1SY2 or SMP chip as a scheduler job: the ISR model and what its frames added up to.
#[derive(Debug)]
pub struct IsrDrive {
    pub model: SyModel,
    pub stats: IsrStats,
}

impl IsrDrive {
    /// The SY1SY2 model, or the SMP model (own FIFO, bias and ring tap) when `smp`.
    pub fn new(smp: bool) -> Self {
        Self {
            model: if smp {
                SyModel::smp(SMP_ISRS_PER_PASS)
            } else {
                SyModel::new(sy_isrs())
            }
            .unpaced(), // D275: recorded ARM streams arrive in groups
            stats: IsrStats::default(),
        }
    }

    /// The drive of a sample-chip preset (`sy`, `smp`); `None` for the poll-loop chips.
    pub fn from_preset(preset: &Preset) -> Option<Self> {
        preset.sy.then(|| Self::new(preset.smp))
    }

    /// Queues one ARM message: opcode 0 of the command FIFO, `DM(word1) = word2`.
    pub fn send(&mut self, m: &Msg) {
        self.model.send(m.word1, m.word2);
    }

    /// One pass: the chip's audio interrupts (`sy_rate`). `(steps, every interrupt ran to its RTI)`; the
    /// first error text stays in the model ([`IsrDrive::take_error`]).
    pub fn run_pass(&mut self, core: &mut Core) -> (u64, bool) {
        let r = self.model.pass(core);
        self.stats.passes += 1;
        for &f in self.model.frames() {
            self.stats.frame(f);
        }
        r
    }

    /// The first error since the last call.
    pub fn take_error(&mut self) -> Option<String> {
        self.model.take_error()
    }
}

#[cfg(test)]
mod tests {
    use super::super::support::rti_core;
    use super::*;
    use crate::runner::live_presets::{org_preset, sy_preset};
    use crate::runner::live_sy::FRAME_POINTER;
    use crate::runner::sy_slots::PACKED_SLICE;

    fn put_frame(core: &mut Core, l: f32, r: f32) {
        core.dm_write(FRAME_POINTER, 0x9_4000).unwrap();
        core.dm_write(0x9_4000, l.to_bits()).unwrap();
        core.dm_write(0x9_4001, r.to_bits()).unwrap();
        // the second frame of an SY interrupt: the packed slice
        for (w, v) in (0x9_4000 + PACKED_SLICE..).zip([l, r]) {
            core.dm_write(w, v.to_bits() >> 1).unwrap();
        }
    }

    #[test]
    fn a_pass_is_one_sy_interrupt_and_one_smp_interrupt_per_frame() {
        assert_eq!(IsrDrive::new(false).model.isrs_per_pass, 1);
        assert_eq!(
            IsrDrive::new(true).model.isrs_per_pass,
            crate::audio_clock::FRAMES_PER_PASS
        );
    }

    #[test]
    fn fnv_matches_the_published_vector() {
        let bytes = |b: &[u8]| {
            b.iter().fold(FNV_OFFSET, |h, &x| {
                (h ^ u64::from(x)).wrapping_mul(FNV_PRIME)
            })
        };
        assert_eq!(bytes(b""), 0xcbf2_9ce4_8422_2325);
        assert_eq!(bytes(b"a"), 0xaf63_dc4c_8601_ec8c);
    }

    #[test]
    fn only_the_sample_chip_presets_make_a_drive() {
        assert!(IsrDrive::from_preset(&org_preset()).is_none());
        let sy = IsrDrive::from_preset(&sy_preset()).unwrap();
        assert_eq!(sy.model.isrs_per_pass, sy_isrs());
        assert_eq!(sy.stats, IsrStats::default());
    }

    #[test]
    fn a_pass_counts_its_frames_and_the_peak_and_digests_the_words() {
        let mut core = rti_core(false);
        put_frame(&mut core, 0.5, -0.75);
        let mut d = IsrDrive::new(false);
        let (steps, ok) = d.run_pass(&mut core);
        assert!(ok && steps > 0, "{:?}", d.take_error());
        let s = d.stats;
        assert_eq!((s.passes, s.frames, s.nonzero_frames), (1, 2, 2));
        assert_eq!((s.peak, s.non_finite), (0.75, 0));
        assert!(s.is_audible());
        // word-wise FNV-1a of the four words of two identical frames
        let mut h = FNV_OFFSET;
        for w in [0.5f32, -0.75, 0.5, -0.75] {
            h = (h ^ u64::from(w.to_bits())).wrapping_mul(FNV_PRIME);
        }
        assert_eq!(s.digest, h);
    }

    #[test]
    fn silence_and_non_finite_words_are_told_apart_from_sound() {
        let mut core = rti_core(false);
        put_frame(&mut core, 0.0, -0.0);
        let mut d = IsrDrive::new(false);
        d.run_pass(&mut core);
        assert_eq!((d.stats.nonzero_frames, d.stats.is_audible()), (0, false));
        put_frame(&mut core, f32::NAN, 0.25);
        d.run_pass(&mut core);
        assert_eq!((d.stats.non_finite, d.stats.peak), (2, 0.25));
        assert!(!d.stats.is_audible(), "a NaN is not sound");
    }

    #[test]
    fn a_different_frame_changes_the_digest() {
        let digest = |l: f32| {
            let mut core = rti_core(false);
            put_frame(&mut core, l, 0.0);
            let mut d = IsrDrive::new(false);
            d.run_pass(&mut core);
            d.stats.digest
        };
        assert_eq!(digest(0.5), digest(0.5));
        assert_ne!(digest(0.5), digest(0.5000001));
    }

    #[test]
    fn a_message_goes_to_the_fifo_queue_of_the_model() {
        let mut d = IsrDrive::new(true);
        d.send(&Msg {
            pass: 0,
            word1: 0x9_5000,
            word2: 7,
        });
        assert_eq!(d.model.queued(), 1);
    }
}
