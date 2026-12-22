//! Canonical FX rate (D329): every per-layer FX chain runs at [`CANON_RATE_HZ`] whatever the host
//! rate is, so its output means the same at 44.1, 48 and 96 kHz.
//!
//! The firmware FX routines (Mod 1, Mod 2, tone stack, compressor, delay, reverb, wah, pump) are
//! per-frame recurrences with coefficients written for one frame rate. Run once per host frame
//! they move every pole, LFO step and comb tap with the host rate (the census of
//! `docs/research/host-rate-census.md`: 24 factory programs over 3 dB or 500 Hz at 96 kHz).
//! [`CanonRate`] resamples the host stream to [`CANON_RATE_HZ`] with a windowed sinc, runs the
//! whole chain there and resamples back. A host at exactly [`CANON_RATE_HZ`] builds no converter
//! (`LayerFxChain::new`), so its output is bit-identical to the output before D329.
//!
//! * Kernels: Blackman windowed sinc, 16 zero crossings per side, cut-off at the lower of the two
//!   Nyquist frequencies, 256 sub-sample phases linearly interpolated (the shape of
//!   [`super::RateMatch`]'s tables, generalised to both directions).
//! * Latency: about 0.4 ms (down kernel half width plus up kernel half width), the same on every
//!   layer and on a bypassed layer, so a bypass switch never changes the delay. The first outputs
//!   are silence.
//! * Real time: tables are built by the first [`CanonRate::new`] of a rate (shared by `Arc`, D478); `process_frame` touches
//!   fixed rings only (no allocation, lock or I/O).
//! * Provenance: [`CANON_RATE_HZ`] is ASSUMED, not the hardware rate. 48 kHz is the rate the
//!   engine's FX were tuned, golden-hashed and compared with the hardware clips at; the firmware's
//!   own frame rate is `FIRMWARE_FRAME_RATE_HZ` = 43,402.34 Hz (VERIFIED, `dsp-frame-rate.md`),
//!   and moving every stage to it is one constant here but a change of every 48 kHz render, so it
//!   needs its own decision (D22). Kernel shape ASSUMED, checked by the tests below (flat to
//!   16 kHz within 0.05 dB, rate independence of a per-frame one-pole).

use std::sync::Arc;

use super::fw_rate_match::{blackman, row, sinc};
use crate::per_rate::PerRate;

/// The rate every FX chain runs at (ASSUMED, see the module docs).
pub const CANON_RATE_HZ: f32 = 48_000.0;
/// Zero crossings per side of the low-pass kernel, in frames of the lower rate.
const ZC: usize = 16;
/// Sub-sample phases of the tables (one extra row closes the interval).
const PHASES: usize = 256;
/// Ring length in frames (power of two, larger than the widest kernel).
const RING: usize = 256;

/// One direction: `in_rate` to `out_rate`.
#[derive(Debug)]
struct Kernel {
    /// Input frames per output frame.
    ratio: f64,
    /// Half width in input frames.
    hw: usize,
    /// `(PHASES + 1) x 2 hw` taps.
    taps: Vec<f32>,
}

impl Kernel {
    fn new(in_rate: f64, out_rate: f64) -> Self {
        let ratio = in_rate / out_rate;
        // Cut-off relative to the input Nyquist frequency.
        let fc = (1.0 / ratio).min(1.0);
        let hw = (ZC as f64 / fc).ceil() as usize + 1;
        let mut taps = vec![0.0f32; (PHASES + 1) * 2 * hw];
        for p in 0..=PHASES {
            let frac = p as f64 / PHASES as f64;
            for i in 0..2 * hw {
                // tap i reads input frame floor(c) - hw + 1 + i, so t = c - m = frac + hw - 1 - i
                let t = frac + hw as f64 - 1.0 - i as f64;
                taps[p * 2 * hw + i] = (fc * sinc(fc * t) * blackman(fc * t / ZC as f64)) as f32;
            }
        }
        Self { ratio, hw, taps }
    }
}

/// Both directions of host rate `fs`, shared by every converter of that rate (D478).
fn shared_kernels(fs: f32) -> [Arc<Kernel>; 2] {
    static DOWN: PerRate<Kernel> = PerRate::new();
    static UP: PerRate<Kernel> = PerRate::new();
    let (h, c) = (f64::from(fs), f64::from(CANON_RATE_HZ));
    let key = h.to_bits();
    [
        DOWN.get(key, || Kernel::new(h, c)),
        UP.get(key, || Kernel::new(c, h)),
    ]
}

/// Streaming resampler over one [`Kernel`]: push input frames, pull output frames.
#[derive(Debug, Clone)]
struct Stream {
    k: Arc<Kernel>,
    ring: [[f32; 2]; RING],
    n_in: u64,
    n_out: u64,
}

impl Stream {
    fn new(k: Arc<Kernel>) -> Self {
        Self {
            k,
            ring: [[0.0; 2]; RING],
            n_in: 0,
            n_out: 0,
        }
    }

    #[inline]
    fn push(&mut self, f: [f32; 2]) {
        self.ring[(self.n_in as usize) % RING] = f;
        self.n_in += 1;
    }

    /// The next output frame, or `None` while the kernel still needs input frames.
    #[inline]
    fn pull(&mut self) -> Option<[f32; 2]> {
        let hw = self.k.hw;
        let c = self.n_out as f64 * self.k.ratio;
        let base = c.floor() as u64;
        if base + hw as u64 >= self.n_in {
            return None;
        }
        let frac = c - base as f64;
        let mut acc = [0.0f32; 2];
        for i in 0..2 * hw {
            if base + 1 + (i as u64) < hw as u64 {
                continue; // before the first frame: zero history
            }
            let m = base + 1 + i as u64 - hw as u64;
            let w = row(&self.k.taps, 2 * hw, frac, i);
            let x = self.ring[(m as usize) % RING];
            acc[0] += w * x[0];
            acc[1] += w * x[1];
        }
        self.n_out += 1;
        Some(acc)
    }
}

/// Runs a chain at [`CANON_RATE_HZ`] inside a host-rate stream.
#[derive(Debug, Clone)]
pub struct CanonRate {
    down: Stream,
    up: Stream,
}

impl CanonRate {
    /// Whether host rate `fs` can be converted (both kernels fit the ring: about 8 kHz to 384 kHz).
    pub fn supports(fs: f32) -> bool {
        let fits =
            |i: f64, o: f64| 2 * ((ZC as f64 / (o / i).min(1.0)).ceil() as usize + 1) <= RING;
        let (h, c) = (f64::from(fs), f64::from(CANON_RATE_HZ));
        (8_000.0..=384_000.0).contains(&fs) && fits(h, c) && fits(c, h)
    }

    /// A converter for host rate `fs` (may build tables; call outside the audio thread).
    pub fn new(fs: f32) -> Self {
        let [down, up] = shared_kernels(fs);
        Self {
            down: Stream::new(down),
            up: Stream::new(up),
        }
    }

    /// One host frame in, one out; `stage` runs once per canonical frame (zero, one or several
    /// times per host frame). The first outputs are silence (the kernel latency).
    #[inline]
    pub fn process_frame(
        &mut self,
        frame: [f32; 2],
        mut stage: impl FnMut([f32; 2]) -> [f32; 2],
    ) -> [f32; 2] {
        self.down.push(frame);
        while let Some(f) = self.down.pull() {
            self.up.push(stage(f));
        }
        self.up.pull().unwrap_or([0.0; 2])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Amplitude of a steady sine of `hz` through the converter with `stage`, at host rate `fs`.
    fn sine_gain(fs: f32, hz: f32, mut stage: impl FnMut([f32; 2]) -> [f32; 2]) -> f64 {
        let mut c = CanonRate::new(fs);
        let (mut s, mut q, mut p) = (0.0f64, 0.0f64, 0.0f64);
        for i in 0..(4_000 + fs as usize) {
            let ph = std::f64::consts::TAU * f64::from(hz) * i as f64 / f64::from(fs);
            let y = c.process_frame([ph.sin() as f32; 2], &mut stage)[0];
            if i >= 4000 {
                s += f64::from(y) * ph.sin();
                q += f64::from(y) * ph.cos();
                p += 1.0;
            }
        }
        2.0 * (s * s + q * q).sqrt() / p
    }

    #[test]
    fn converters_of_one_rate_share_their_kernels() {
        let (a, b) = (CanonRate::new(96_000.0), CanonRate::new(96_000.0));
        assert!(Arc::ptr_eq(&a.down.k, &b.down.k) && Arc::ptr_eq(&a.up.k, &b.up.k));
        assert!(!Arc::ptr_eq(&a.down.k, &a.up.k));
        assert!(!Arc::ptr_eq(&a.down.k, &CanonRate::new(44_100.0).down.k));
        assert_eq!(a.down.k.taps, Kernel::new(96_000.0, 48_000.0).taps);
        assert_eq!(a.up.k.taps, Kernel::new(48_000.0, 96_000.0).taps);
    }

    #[test]
    fn supports_covers_common_host_rates() {
        for fs in [
            22_050.0, 44_100.0, 48_000.0, 88_200.0, 96_000.0, 176_400.0, 192_000.0,
        ] {
            assert!(CanonRate::supports(fs), "{fs}");
        }
        assert!(!CanonRate::supports(4_000.0));
        assert!(!CanonRate::supports(768_000.0));
    }

    #[test]
    fn identity_stage_is_flat_to_16_khz_within_0_05_db() {
        for fs in [44_100.0f32, 96_000.0, 192_000.0] {
            for hz in [100.0f32, 1_000.0, 8_000.0, 16_000.0] {
                let g = sine_gain(fs, hz, |f| f);
                assert!(
                    (20.0 * g.log10()).abs() < 0.05,
                    "{fs} Hz host, {hz} Hz: {g}"
                );
            }
        }
    }

    #[test]
    fn a_per_frame_one_pole_has_the_same_response_at_every_host_rate() {
        // y += 0.2 (x - y) per canonical frame: the response in Hz is that of 48 kHz.
        let gain = |fs: f32, hz: f32| {
            let mut y = [0.0f32; 2];
            sine_gain(fs, hz, move |x| {
                y[0] += 0.2 * (x[0] - y[0]);
                y[1] += 0.2 * (x[1] - y[1]);
                y
            })
        };
        for hz in [500.0f32, 2_000.0, 6_000.0] {
            let r = gain(48_000.0, hz);
            for fs in [44_100.0f32, 96_000.0] {
                let g = gain(fs, hz);
                assert!(
                    (20.0 * (g / r).log10()).abs() < 0.15,
                    "{fs} Hz host, {hz} Hz: {g} vs {r}"
                );
            }
        }
    }

    #[test]
    fn silence_stays_silent_and_the_latency_is_a_fraction_of_a_millisecond() {
        let mut c = CanonRate::new(96_000.0);
        let mut first = None;
        for i in 0..400 {
            let x = if i == 0 { 1.0 } else { 0.0 };
            let y = c.process_frame([x, x], |f| f);
            if first.is_none() && y[0].abs() > 0.1 {
                first = Some(i);
            }
        }
        let n = first.expect("the impulse comes out");
        assert!(n < 96, "latency {n} host frames at 96 kHz");
    }
}
