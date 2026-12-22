//! Frame adapter that runs the firmware Amp EQ (opt-in, `FirmwareFx::eq`): the ported tone stack
//! `0x1243F4` ([`super::FwToneStack2`], bit exact against the `sharc-fx` oracle) with the words
//! the ARM sends for `kAmpTreble`, `kAmpBass`, `kAmpMid` and `kAmpMidFreq`.
//!
//! The routine runs once per call on two stereo frames, so the stage collects two frames,
//! processes them and releases them one block later: **latency 2 frames** (46 us at 48 kHz), the
//! first two output frames are silence. Allocation free and `Copy`.
//!
//! The FX image holds a second routine for the same words, `0x124497` ([`super::FwToneStack4`],
//! four frames per call, treble shelf first; not the same filter once bass and mid are both set).
//! VERIFIED (boot log,
//! `tools/fx_tone_rows.py`): the ARM installs it on the three synth Amp units and `0x1243F4` on the
//! two piano units. [`FwEqStage::with_frames`] with 4 runs it (opt-in
//! `LayerFxChain::eq_frames`, latency 4 frames), with the same piano words: the synth unit's own
//! words are not wired (`docs/research/fx-eq-words.md` s8).
//!
//! Provenance (`docs/research/fx-eq-words.md`):
//! * VERIFIED: the routine (oracle, `tests_resonant_golden.rs`); every treble, bass and mid word
//!   at the captured counts (`fw_map` and `fw_eq_tables`, piano and organ units equal).
//! * VERIFIED (by the tests below, from the ported routine): with `L = 1` the high shelf has
//!   Nyquist gain `1 + F`, the bass feed has DC gain `1 + A`, and gain 0 is the identity.
//! * ASSUMED: smoothing `k = 0.99078` (the FX per-call smoother of `fx-dsp-map.md` s5; it only
//!   sets how fast a knob move settles), clip bound `L = 1.0` (the oracle golden context holds
//!   it), the product form of the joint mid words and the interpolation between captured
//!   indices (`fw_eq_tables`), and that the organ unit runs the same recurrence (its words equal
//!   the piano's; its routine layout is not decoded).
//! * Memo (idle cost, issue #691): the target words and the mid frequency index are pure functions
//!   of the four knobs and `Hz`, but `LayerFxChain` re-derives them every frame (`ln` / `exp` and a
//!   128 step table scan, about a third of an idle rack). The stage keeps the last inputs (bit
//!   compare) and their result, so a frame with unchanged knobs reuses the identical `f32` words.
//!   Bit-identical by construction; proved against the unmemoized path by `memo_*` tests.
//! * The recurrence runs at the engine rate, the firmware at 43,402.34 Hz
//!   (`docs/research/dsp-frame-rate.md`): every corner and centre frequency is `fs / 43402.34`
//!   higher (1.106 at 48 kHz). The words are not rescaled (kept bit for bit).

use super::fw_eq_stack::Stack;
use super::fw_eq_tables as mid;
use super::fw_map::{tone_bass_smoother, tone_shelf_gain, tone_shelf_pole};
use super::fw_tone_stack::{ctx, CTX_WORDS};

/// ASSUMED: per-call parameter smoother `k` (`0x3F7DA3C2`, `0.99078`, the FX smoothing constant).
const SMOOTH_K: f32 = f32::from_bits(0x3F7D_A3C2);
/// ASSUMED: clip bound and output reference `L` of the tone stack (1.0 in the oracle golden).
const LIMIT: f32 = 1.0;

/// `(offset, word)` target pairs of one setting.
type TargetWords = [(i32, f32); 8];

/// The tone stack context words of a setting: `(offset, word)` target pairs and their smoothed
/// state copies (`+2` words above the target for the five smoothed pairs).
fn target_words(bass: f32, mid_counts: f32, treble: f32, freq: f32) -> TargetWords {
    let (b, c, d) = mid::words(mid_counts, freq);
    [
        (-0x20, tone_shelf_gain(bass)),
        (-0x1F, b),
        (-0x1C, tone_shelf_pole(treble)),
        (-0x1B, tone_shelf_gain(treble)),
        (-0x17, c),
        (-0x18, d),
        (-0x14, tone_bass_smoother(bass)),
        (-0x11, SMOOTH_K),
    ]
}

/// Firmware EQ stage: tone stack plus the frame buffers of one call.
#[derive(Debug, Clone, Copy)]
pub(super) struct FwEqStage {
    stack: Stack,
    input: [[f32; 2]; 4],
    output: [[f32; 2]; 4],
    pos: usize,
    /// Memo of [`target_words`]: input bits `(bass, mid, treble, freq)` and the words they gave.
    pub(super) targets: Option<([u32; 4], TargetWords)>,
    /// Memo of [`freq_index_of_hz`]: `(hz bits, index)`.
    pub(super) freq: Option<(u32, f32)>,
    /// `false` re-derives both on every call (the reference path of the `memo_*` tests).
    pub(super) memo: bool,
}

impl FwEqStage {
    /// The 2-frame stage (test shorthand for [`Self::with_frames`]).
    #[cfg(test)]
    pub(super) fn new(bass: f32, mid: f32, treble: f32, freq: f32) -> Self {
        Self::with_frames(2, bass, mid, treble, freq)
    }

    /// Stage for `bass`, `mid`, `treble` counts (`-60..=60`) and mid frequency index `freq`
    /// (`0..=127`) on the routine of `frames` frames per call (4 picks `0x124497`, anything else
    /// `0x1243F4`), settled: the smoothed words start at their targets.
    pub(super) fn with_frames(frames: usize, bass: f32, mid: f32, treble: f32, freq: f32) -> Self {
        let mut stack = Stack::new(frames);
        stack.set_value(ctx::LIMIT, LIMIT);
        let mut s = Self {
            stack,
            input: [[0.0; 2]; 4],
            output: [[0.0; 2]; 4],
            pos: 0,
            targets: None,
            freq: None,
            memo: true,
        };
        s.set(bass, mid, treble, freq, true);
        s
    }

    /// Moves the targets; the routine's own smoother glides there unless `settle`.
    pub(super) fn set(&mut self, bass: f32, mid: f32, treble: f32, freq: f32, settle: bool) {
        let key = [
            bass.to_bits(),
            mid.to_bits(),
            treble.to_bits(),
            freq.to_bits(),
        ];
        let words = match self.targets {
            Some((k, w)) if k == key && self.memo => w,
            _ => {
                let w = target_words(bass, mid, treble, freq);
                self.targets = Some((key, w));
                w
            }
        };
        for (off, v) in words {
            self.stack.set_value(off, v);
            // smoothed copies: A -0x1E, B -0x1D, E -0x1A, F -0x19, C -0x15, D -0x16
            let copy = match off {
                -0x20 | -0x1F | -0x1C | -0x1B | -0x17 | -0x18 => Some(off + 2),
                _ => None,
            };
            if let (true, Some(c)) = (settle, copy) {
                self.stack.set_value(c, v);
            }
            // `0x124497` reads the level words G (-0x13) and -0x12 before it recomputes them, so a
            // settled stage must hold them too (`0x1243F4` computes them first).
            let level = match off {
                -0x1C => Some(-0x13),
                -0x1B => Some(-0x12),
                _ => None,
            };
            if let (true, Some(l)) = (settle, level) {
                self.stack.set_value(l, (LIMIT - v) / 2.0);
            }
        }
    }

    /// Frames per call of the routine this stage runs (2 or 4).
    pub(super) const fn frames(&self) -> usize {
        self.stack.frames()
    }

    /// The 32 context words (`I1 - 0x20 ..= I1 - 0x01`), for the oracle install (`fw_live`).
    pub(super) fn words(&self) -> &[u32; CTX_WORDS] {
        self.stack.words()
    }

    /// [`freq_index_of_hz`] of the stage's own memo: the scan runs only when `hz` changed.
    #[inline]
    pub(super) fn freq_index_of_hz(&mut self, hz: f32) -> f32 {
        match self.freq {
            Some((bits, idx)) if bits == hz.to_bits() && self.memo => idx,
            _ => {
                let idx = freq_index_of_hz(hz);
                self.freq = Some((hz.to_bits(), idx));
                idx
            }
        }
    }

    /// Pushes one frame and returns the frame of the previous block at the same position.
    #[inline]
    pub(super) fn process_frame(&mut self, frame: [f32; 2]) -> [f32; 2] {
        let out = self.output[self.pos];
        self.input[self.pos] = frame;
        self.pos += 1;
        if self.pos == self.stack.frames() {
            self.pos = 0;
            let mut block = self.input;
            self.stack.process(&mut block);
            self.output = block;
        }
        out
    }
}

/// Counts `-60..=60` of a gain in dB (the engine's `0.25 dB` per count), rounded.
pub(super) fn counts_of_db(db: f32) -> f32 {
    (db / super::EQ_GAIN_DB_PER_COUNT)
        .round()
        .clamp(-60.0, 60.0)
}

/// Mid frequency index for the stage: `hint` (the file's exact index) while it still names `hz`,
/// else the nearest display step ([`freq_index_of_hz`]). VERIFIED (D234): the file index is the
/// `kAmpMidFreq` cell the firmware recalls; Hz alone cannot tell the repeated display steps apart.
pub(super) fn freq_index(hz: f32, hint: Option<u8>) -> f32 {
    match hint {
        Some(i) if super::EQ_FREQ_HZ.get(usize::from(i)) == Some(&hz) => f32::from(i),
        _ => freq_index_of_hz(hz),
    }
}

/// Mid frequency index (`0..=127`) of a frequency in Hz: the nearest display step.
pub(super) fn freq_index_of_hz(hz: f32) -> f32 {
    let target = hz.max(1.0).ln();
    let mut best = (f32::MAX, 0usize);
    for (i, f) in super::EQ_FREQ_HZ.iter().enumerate() {
        let d = (f.ln() - target).abs();
        if d < best.0 {
            best = (d, i);
        }
    }
    best.1 as f32
}

const _: () = assert!(CTX_WORDS == 32);

#[cfg(test)]
mod tests {
    use super::*;

    /// Steady-state gain of the stage for a sine of `cycles` per sample, in dB.
    fn gain_db(stage: &mut FwEqStage, cycles: f32) -> f32 {
        let n = 20_000;
        let (mut i2, mut o2) = (0.0f64, 0.0f64);
        for k in 0..n {
            let x = 0.1 * (2.0 * std::f32::consts::PI * cycles * k as f32).sin();
            let y = stage.process_frame([x, x])[0];
            if k >= n / 2 {
                i2 += f64::from(x * x);
                o2 += f64::from(y * y);
            }
        }
        (10.0 * (o2 / i2).log10()) as f32
    }

    #[test]
    fn neutral_setting_is_a_two_frame_delay() {
        let mut s = FwEqStage::new(0.0, 0.0, 0.0, 64.0);
        let x: Vec<f32> = (0..16)
            .map(|k| ((k * 7 % 11) as f32 - 5.0) * 0.05)
            .collect();
        let y: Vec<f32> = x.iter().map(|&v| s.process_frame([v, -v])[0]).collect();
        assert_eq!(&y[..2], &[0.0, 0.0], "two silent frames");
        for k in 2..16 {
            assert!(
                (y[k] - x[k - 2]).abs() < 1e-6,
                "frame {k}: {} {}",
                y[k],
                x[k - 2]
            );
        }
    }

    #[test]
    fn treble_gain_at_nyquist_is_one_plus_f() {
        for counts in [-60.0f32, -30.0, 30.0, 60.0] {
            let mut s = FwEqStage::new(0.0, 0.0, counts, 64.0);
            let want = 20.0 * (1.0 + tone_shelf_gain(counts)).log10();
            let got = gain_db(&mut s, 0.5 - 1e-4);
            assert!((got - want).abs() < 0.05, "{counts}: {got} against {want}");
        }
        // the boost side stops 0.23 dB short of the engine's 15 dB, the cut side is 15.02 dB
        assert!(20.0 * (1.0 + tone_shelf_gain(60.0)).log10() < 14.8);
        assert!(20.0 * (1.0 + tone_shelf_gain(-60.0)).log10() < -14.9);
    }

    #[test]
    fn bass_gain_at_dc_is_one_plus_a() {
        for counts in [-60.0f32, -30.0, 30.0, 60.0] {
            let mut s = FwEqStage::new(counts, 0.0, 0.0, 64.0);
            let want = 20.0 * (1.0 + tone_shelf_gain(counts)).log10();
            let got = gain_db(&mut s, 0.0001);
            assert!((got - want).abs() < 0.1, "{counts}: {got} against {want}");
        }
    }

    #[test]
    fn mid_band_boosts_and_cuts_around_a_centre_that_follows_the_index() {
        let peak = |counts: f32, idx: f32| -> (f32, f32) {
            let mut best = (f32::MIN, 0.0);
            for k in 1..120 {
                let cycles = 0.0008 * 1.07f32.powi(k);
                if cycles >= 0.5 {
                    break;
                }
                let mut s = FwEqStage::new(0.0, counts, 0.0, idx);
                let g = gain_db(&mut s, cycles);
                let g = if counts < 0.0 { -g } else { g };
                if g > best.0 {
                    best = (g, cycles);
                }
            }
            best
        };
        let (boost, at_boost) = peak(60.0, 64.0);
        let (cut, at_cut) = peak(-60.0, 64.0);
        assert!(boost > 8.0, "boost {boost} dB");
        assert!(cut > 8.0, "cut {cut} dB");
        assert!((at_boost / at_cut - 1.0).abs() < 0.2, "{at_boost} {at_cut}");
        let (_, low) = peak(60.0, 20.0);
        let (_, high) = peak(60.0, 110.0);
        assert!(low < at_boost && at_boost < high, "{low} {at_boost} {high}");
    }

    #[test]
    fn stays_finite_on_full_scale_noise_at_the_extremes() {
        let mut s = FwEqStage::new(60.0, 60.0, 60.0, 127.0);
        let mut seed = 12345u32;
        for _ in 0..50_000 {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            let x = (seed >> 8) as f32 / 8_388_608.0 - 1.0;
            let y = s.process_frame([x, -x]);
            assert!(y[0].is_finite() && y[1].is_finite() && y[0].abs() < 100.0);
        }
    }

    #[test]
    fn engine_units_map_to_counts_and_indices() {
        assert_eq!(counts_of_db(3.75), 15.0);
        assert_eq!(counts_of_db(-40.0), -60.0);
        assert_eq!(freq_index_of_hz(200.0), 0.0);
        assert_eq!(freq_index_of_hz(8000.0), 127.0);
        let i = freq_index_of_hz(1000.0);
        assert!((i - 64.0).abs() <= 3.0, "{i}");
    }

    /// Below the clip the two routines agree while bass or mid is neutral. With both set they do
    /// not: `0x1243F4` feeds the mid section the previous raw input, `0x124497` the previous bass
    /// shelf output (both VERIFIED against the oracle, `tools/fx_vs_oracle.py` `EQ2-*`, `EQ4-*`).
    #[test]
    fn the_four_frame_stack_agrees_with_the_two_frame_one_until_bass_and_mid_meet() {
        let gains = |bass: f32, mid: f32, treble: f32, cycles: f32| {
            let mut two = FwEqStage::new(bass, mid, treble, 64.0);
            let mut four = FwEqStage::with_frames(4, bass, mid, treble, 64.0);
            assert_eq!((two.frames(), four.frames()), (2, 4));
            (gain_db(&mut two, cycles), gain_db(&mut four, cycles))
        };
        for (bass, mid, treble) in [(40.0f32, 0.0, 0.0), (0.0, 50.0, -30.0), (-60.0, 0.0, 60.0)] {
            for cycles in [0.001f32, 0.01, 0.05, 0.2, 0.4] {
                let (a, b) = gains(bass, mid, treble, cycles);
                assert!(
                    (a - b).abs() < 0.01,
                    "{bass} {mid} {treble} {cycles}: {a} {b}"
                );
            }
        }
        let (a, b) = gains(-60.0, -60.0, 0.0, 0.001);
        assert!((a - b).abs() > 0.3, "bass and mid together: {a} {b}");
    }

    #[test]
    fn the_four_frame_stage_is_settled_from_the_first_call() {
        // neutral setting: a pure 4-frame delay, which needs the level word G = 0.5 from the start
        let mut s = FwEqStage::with_frames(4, 0.0, 0.0, 0.0, 64.0);
        let x: Vec<f32> = (0..16)
            .map(|k| ((k * 7 % 11) as f32 - 5.0) * 0.05)
            .collect();
        let y: Vec<f32> = x.iter().map(|&v| s.process_frame([v, -v])[0]).collect();
        assert_eq!(&y[..4], &[0.0; 4], "four silent frames");
        for k in 4..16 {
            assert!(
                (y[k] - x[k - 4]).abs() < 1e-6,
                "frame {k}: {} {}",
                y[k],
                x[k - 4]
            );
        }
    }

    #[test]
    fn retargeting_glides_unless_settled() {
        let mut glide = FwEqStage::new(0.0, 0.0, 0.0, 64.0);
        glide.set(0.0, 0.0, 60.0, 64.0, false);
        let mut settled = FwEqStage::new(0.0, 0.0, 0.0, 64.0);
        settled.set(0.0, 0.0, 60.0, 64.0, true);
        let first = |s: &mut FwEqStage| {
            let mut out = 0.0f32;
            for k in 0..4 {
                let x = if k % 2 == 0 { 0.1 } else { -0.1 };
                out = s.process_frame([x, x])[0];
            }
            out.abs()
        };
        assert!(
            first(&mut settled) > first(&mut glide),
            "the glide starts below the target"
        );
    }
}
