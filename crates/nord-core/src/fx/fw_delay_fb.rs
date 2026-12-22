//! The two feedback-path pieces of the firmware delay routine `0x1206B0` that the engine delay can
//! run on its own: the high-pass / low-pass all-pass pair of `kDlyFbkFilt` and the send matrix of
//! `kDlyFbkPingPong`. [`super::FwDelay`] uses the same kernels, so its oracle golden vectors and
//! `tests_wired_words.rs` cover them (`docs/research/fx-delay-feedback-words.md`).

use super::DelayFilterMode;

/// One channel of the cascade: a first-order high-pass with pole `a1`, then a first-order low-pass
/// with pole `-a2`, both built from an all-pass with gain `(1 + a) / 2`. `s` is the two states.
///
/// VERIFIED: routine `0x1206B0` words `c[-0xB]` (`a1`) and `c[-0xA]` (`a2`); checked against the
/// `sharc-fx` oracle by `fw_delay::tests` and `tests_wired_words.rs`.
#[inline]
pub(super) fn cascade(a1: f32, a2: f32, s: &mut [f32; 2], x: f32) -> f32 {
    let v = (1.0 + a1) / 2.0 * x;
    let y1 = s[0] + v;
    s[0] = y1 * a1 - v;
    let u = (1.0 + a2) / 2.0 * y1;
    let y2 = s[1] + u;
    s[1] = u - y2 * a2;
    y2
}

/// Matrix words of the sends: `g_in` (`c[-0x1B]`), `ll rr xl xr rl lr` (`c[-0x1A ..= -0x15]`).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct SendMatrix {
    pub g_in: f32,
    pub ll: f32,
    pub rr: f32,
    pub xl: f32,
    pub xr: f32,
    pub rl: f32,
    pub lr: f32,
}

impl SendMatrix {
    /// The words the ARM writes with `kDlyFbkPingPong` on, for input send `send` (`kDlyMix`) and
    /// feedback `fb` (`kDlyFbkAmt / 127`): the input enters the left line only, as
    /// `send * (l + r) / 2`; the left repeat crosses to the right at unity and only the way back
    /// is scaled by `fb`.
    ///
    /// VERIFIED: ARM harness run at `kDlyMix` 32, 64, 127 and `kDlyFbkAmt` 0, 30, 64, 100, 127
    /// (`docs/research/fx-delay-feedback-words.md` s2): `g_in = ll = rr = xr = 0`,
    /// `xl = send / 2`, `rl = fb`, `lr = 1`.
    pub fn ping_pong(send: f32, fb: f32) -> Self {
        Self {
            g_in: 0.0,
            ll: 0.0,
            rr: 0.0,
            xl: send / 2.0,
            xr: 0.0,
            rl: fb,
            lr: 1.0,
        }
    }

    /// `[left, right]` sends of one frame from the input `x` and the previous taps `p`.
    #[inline]
    pub fn sends(&self, x: [f32; 2], p: [f32; 2]) -> [f32; 2] {
        let [l, r] = x;
        let [pl, pr] = p;
        [
            l * self.g_in + (r + l) * self.xl + (pl * self.ll + pr * self.rl),
            r * self.g_in + (l + r) * self.xr + (pr * self.rr + pl * self.lr),
        ]
    }
}

/// First-order bilinear pole of a corner at `hz` for frame rate `fs`.
fn pole(hz: f64, fs: f64) -> f64 {
    let t = (std::f64::consts::PI * hz.min(0.49 * fs) / fs).tan();
    (1.0 - t) / (1.0 + t)
}

/// `(a1, a2)` of the cascade for a filter mode at feedback `fb01` (`kDlyFbkAmt / 127`) and frame
/// rate `fs`. Each word is linear in `fb01` between the poles of two corner frequencies; `Off` is
/// not a bypass (5 Hz high-pass, 7.5 kHz low-pass).
///
/// The table is the default filter. It reads the words at half the rate of their unit, so the
/// firmware's corners are twice these ([`design_rate`]).
///
/// | mode | high-pass Hz (fb 0 .. 127) | low-pass Hz |
/// |---|---|---|
/// | Off | 5 | 7500 |
/// | Lp | 5 | 750 .. 1000 |
/// | Hp | 87.5 .. 62.5 | 7500 |
/// | Bp | 87.5 .. 50 | 750 .. 1000 |
///
/// VERIFIED: ARM harness, all 128 `kDlyFbkAmt` values of all four modes on a synth unit (words at
/// 43,402.34 Hz) and a piano unit (words at half that rate), within 2 ulp
/// (`tools/fx_delay_fb_words.py`, `docs/research/fx-delay-feedback-words.md` s3). The corner
/// frequencies are rate independent, so the engine evaluates them at its own rate.
pub(super) fn feedback_poles(mode: DelayFilterMode, fb01: f32, fs: f32) -> (f32, f32) {
    let (hp, lp): ([f64; 2], [f64; 2]) = match mode {
        DelayFilterMode::Off => ([5.0, 5.0], [7500.0, 7500.0]),
        DelayFilterMode::Lp => ([5.0, 5.0], [750.0, 1000.0]),
        DelayFilterMode::Hp => ([87.5, 62.5], [7500.0, 7500.0]),
        DelayFilterMode::Bp => ([87.5, 50.0], [750.0, 1000.0]),
    };
    let (fs, x) = (f64::from(fs), f64::from(fb01.clamp(0.0, 1.0)));
    let lerp = |f: [f64; 2]| {
        let (a, b) = (pole(f[0], fs), pole(f[1], fs));
        a + (b - a) * x
    };
    (lerp(hp) as f32, -lerp(lp) as f32)
}

/// The rate the words are worked out at: the engine's `fs`, or half of it under
/// `FirmwareFx::delay_fb_unit_rate`, which puts every corner of [`feedback_poles`] an octave up.
///
/// VERIFIED: the ARM writes its words for the sample rate of the unit (86,804.69 Hz synth,
/// 43,402.34 Hz piano and organ, `docs/research/fx-unit-rates.md`), twice the rates the corner
/// table was read at, so the firmware's corners are twice the table's.
pub(super) fn design_rate(fs: f32, unit_rate: bool) -> f32 {
    if unit_rate {
        fs / 2.0
    } else {
        fs
    }
}

/// State of the engine delay's firmware feedback filter: both channels and the cached words.
#[derive(Debug, Clone, Copy)]
pub(super) struct FeedbackFilter {
    states: [[f32; 2]; 2],
    key: (DelayFilterMode, u32, u32),
    words: (f32, f32),
}

impl Default for FeedbackFilter {
    fn default() -> Self {
        Self {
            states: [[0.0; 2]; 2],
            key: (DelayFilterMode::Off, u32::MAX, 0),
            words: (0.0, 0.0),
        }
    }
}

impl FeedbackFilter {
    /// `[[s1, s2]; channel]`, for the oracle null test.
    #[cfg(test)]
    pub fn states(&self) -> [[f32; 2]; 2] {
        self.states
    }

    /// Filters the two values about to be written into the delay line. Allocation free; the words
    /// are recomputed only when the mode, the feedback or the rate change.
    #[inline]
    pub fn process(&mut self, mode: DelayFilterMode, fb01: f32, fs: f32, x: [f32; 2]) -> [f32; 2] {
        let key = (mode, fb01.to_bits(), fs.to_bits());
        if key != self.key {
            self.key = key;
            self.words = feedback_poles(mode, fb01, fs);
        }
        let (a1, a2) = self.words;
        std::array::from_fn(|ch| cascade(a1, a2, &mut self.states[ch], x[ch]))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const F_SY: f32 = 43_402.34;

    /// Words the ARM wrote (synth unit at `F_SY`, piano unit at half of it), bit patterns.
    #[rustfmt::skip]
    const CAPTURED: [(DelayFilterMode, u32, f32, u32, u32); 8] = [
        (DelayFilterMode::Off, 64, F_SY, 0x3f7f_d094, 0xbe7d_5525),
        (DelayFilterMode::Lp, 0, F_SY, 0x3f7f_d094, 0xbf65_9c8f),
        (DelayFilterMode::Lp, 64, F_SY, 0x3f7f_d094, 0xbf61_7743),
        (DelayFilterMode::Hp, 127, F_SY, 0x3f7d_b1b4, 0xbe7d_5525),
        (DelayFilterMode::Bp, 100, F_SY, 0x3f7d_dc72, 0xbf5f_2249),
        (DelayFilterMode::Off, 64, F_SY / 2.0, 0x3f7f_a132, 0x3e9e_932f),
        (DelayFilterMode::Lp, 127, F_SY / 2.0, 0x3f7f_a132, 0xbf3e_dad8),
        (DelayFilterMode::Bp, 0, F_SY / 2.0, 0x3f79_9864, 0xbf4d_ad05),
    ];

    #[test]
    fn closed_form_reproduces_the_captured_arm_words() {
        for (mode, fb, fs, a1, a2) in CAPTURED {
            let (g1, g2) = feedback_poles(mode, fb as f32 / 127.0, fs);
            for (got, want) in [(g1, a1), (g2, a2)] {
                let ulp = got.to_bits().abs_diff(want);
                assert!(ulp <= 2, "{mode:?} fb {fb} fs {fs}: {got} {ulp} ulp");
            }
        }
    }

    #[test]
    fn at_the_unit_rate_the_firmware_words_need_corners_an_octave_up() {
        // the captured words belong to units running at twice the rate the table was read at
        for (mode, fb, fs, a1, a2) in CAPTURED {
            let unit_rate = 2.0 * fs;
            let at = design_rate(unit_rate, true);
            let (g1, g2) = feedback_poles(mode, fb as f32 / 127.0, at);
            for (got, want) in [(g1, a1), (g2, a2)] {
                assert!(
                    got.to_bits().abs_diff(want) <= 2,
                    "{mode:?} fb {fb} fs {fs}"
                );
            }
        }
        // the low-pass of `Off` is at -3 dB near 15 kHz in place of 7.5 kHz
        let gain_at = |unit_rate: bool, hz: f32| {
            let mut f = FeedbackFilter::default();
            let w = std::f32::consts::TAU * hz / 48_000.0;
            (0..4800)
                .map(|n| {
                    let x = [(w * n as f32).sin(); 2];
                    f.process(
                        DelayFilterMode::Off,
                        0.5,
                        design_rate(48_000.0, unit_rate),
                        x,
                    )[0]
                })
                .skip(960)
                .fold(0.0f32, |m, v| m.max(v.abs()))
        };
        assert!((gain_at(false, 7500.0) - 0.707).abs() < 0.02);
        assert!((gain_at(true, 15_000.0) - 0.707).abs() < 0.02);
    }

    #[test]
    fn cascade_passes_the_band_and_blocks_dc_and_nyquist_side() {
        let (a1, a2) = feedback_poles(DelayFilterMode::Bp, 0.5, 48_000.0);
        let gain = |hz: f32| {
            let mut s = [0.0; 2];
            let mut peak = 0.0f32;
            for n in 0..48_000 {
                let y = cascade(a1, a2, &mut s, (TAU_F * hz * n as f32 / 48_000.0).sin());
                if n > 24_000 {
                    peak = peak.max(y.abs());
                }
            }
            peak
        };
        const TAU_F: f32 = std::f32::consts::TAU;
        assert!(gain(300.0) > 0.8 && gain(10.0) < 0.2 && gain(12_000.0) < 0.15);
    }

    #[test]
    fn ping_pong_matrix_sends_the_input_left_and_crosses_at_unity() {
        let m = SendMatrix::ping_pong(0.25, 0.5);
        assert_eq!(m.sends([1.0, 0.5], [0.0, 0.0]), [0.1875, 0.0]);
        assert_eq!(m.sends([0.0, 0.0], [1.0, 0.0]), [0.0, 1.0]);
        assert_eq!(m.sends([0.0, 0.0], [0.0, 1.0]), [0.5, 0.0]);
    }

    #[test]
    fn filter_follows_a_mode_change() {
        let mut f = FeedbackFilter::default();
        let a = f.process(DelayFilterMode::Off, 0.5, 48_000.0, [1.0, 1.0]);
        let mut g = FeedbackFilter::default();
        let b = g.process(DelayFilterMode::Lp, 0.5, 48_000.0, [1.0, 1.0]);
        assert!(a[0] > b[0]);
    }
}
