//! The per-pass resonance smoother of the ORG core 2 synth strip (opt-in `--synth-res-smooth`).
//!
//! The ARM writes `kFltRes` as the float `w = knob / 127 - 0.5` into the layer common word 7. The
//! pass (`0x1260BC..0x1261CC`, a 3-instruction multiply-accumulate unrolled over the strip words
//! 8, 9, 10 against the common words 6, 7, 8) moves the strip word 9 toward it once per pass,
//! `w9 <- 0.995 w9 + 0.005 w`, and `0x126926..` turns it into the stage position
//! `W28 = FIX((w9 + 0.5) * 0.5 * 2^32)`, i.e. `64 + 128 w9` table indexes
//! (`docs/research/synth-filter-links.md` s2, `docs/research/synth-res-mac.md`). A knob move
//! during a note therefore glides with a time constant of about 200 passes (about 19 ms at the
//! SY frame rate) instead of stepping. The settled map is `resonance_position`.
//!
//! Spec: `docs/specs/synth-engine.md` s4.6. Golden: `docs/research/data/synth-res-step.csv`.

/// VERIFIED: smoother pole, float word `0.995` (`R12 = 0x3F7EB852`, listing `0x24C18A` of the ORG
/// core 2 SRAM image, `0x1260C5`); the stored strip word 9 of three knob steps (1800 passes) equals
/// the model bit for bit (`tests::native_smoother_equals_the_oracle_step_traces`, golden
/// `docs/research/data/synth-res-step.csv`, `tools/synth_filter_links.py res-step`), max err 0.
pub const RES_SMOOTH_POLE: f32 = 0.995;
/// VERIFIED: smoother input gain, float word `0x3BA3D70A` (`R14`, listing `0x24C190`, address `0x1260C8`), `= 0.005f32`;
/// same golden, max err 0.
pub const RES_SMOOTH_GAIN: f32 = 0.005;
/// VERIFIED: the registers are 40-bit extended floats (32-bit significand, round to nearest even
/// between operations) and the store to the 32-bit DM word truncates; same golden, max err 0.
/// Round to nearest per float32 operation fails 1 pass in 2.
const REG_SIGNIFICAND_BITS: u32 = 32;
/// VERIFIED: `W28 = FIX((w9 + 0.5) * 0.5 * 2^32)`: the sum rounds to 32 bits, `FIX` rounds half to
/// even; `W28` equals the oracle word on all 1800 passes. ASSUMED: the `0.5` LFO factor is the idle
/// value (`docs/research/synth-stage-equations.md` s4).
const W28_SCALE: f64 = 2_147_483_648.0; // 2^31 = 0.5 (LFO) * 2^32 (FIX scale)

/// Resonance smoother state of one layer (the firmware keeps one `w9` per strip; all strips see
/// the same target, so one state per layer is equal).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ResonanceSmoother {
    /// `w9`; `None` until the first pass, which snaps to the target (a layer that has been idle
    /// for seconds has settled).
    w: Option<f32>,
    /// Engine frames accumulated toward the next pass.
    acc: f32,
}

/// Rounds the f64 value toward zero to the nearest float32 at or below its magnitude (the store
/// of a 40-bit register to a 32-bit DM word).
#[inline]
fn trunc_f32(x: f64) -> f32 {
    let f = x as f32;
    if f64::from(f).abs() > x.abs() {
        f32::from_bits(f.to_bits() - 1)
    } else {
        f
    }
}

/// Rounds `x` to [`REG_SIGNIFICAND_BITS`] significant bits, nearest even (one 40-bit ALU result).
/// The f64 significand has 53 bits, so a product of two float32 words is exact; a sum is exact
/// while the exponents differ by at most 21 and otherwise within one f64 ulp.
#[inline]
fn round_register(x: f64) -> f64 {
    let drop = 53 - REG_SIGNIFICAND_BITS;
    let bits = x.to_bits();
    let rem = bits & ((1u64 << drop) - 1);
    let half = 1u64 << (drop - 1);
    let mut kept = bits & !((1u64 << drop) - 1);
    if rem > half || (rem == half && (kept >> drop) & 1 == 1) {
        kept += 1u64 << drop;
    }
    f64::from_bits(kept)
}

/// `FIX` of the 40-bit value `v` to an integer, round half to even.
#[inline]
fn fix_half_even(v: f64) -> f64 {
    let n = v.floor();
    let r = v - n;
    if r > 0.5 || (r == 0.5 && n % 2.0 != 0.0) {
        n + 1.0
    } else {
        n
    }
}

impl ResonanceSmoother {
    /// State of the firmware at boot (`w9 = 0`, position 64), the oracle start.
    pub fn centred() -> Self {
        Self {
            w: Some(0.0),
            acc: 0.0,
        }
    }

    /// One firmware pass toward `target` (`knob / 127 - 0.5`): `F0 = w * 0.995`, `F1 = target *
    /// 0.005`, `F0 = F0 + F1`, each rounded to a 40-bit register, then the truncating DM store.
    #[inline]
    pub fn pass(&mut self, target: f32) {
        let w = match self.w {
            None => target,
            Some(w) => {
                let p = round_register(f64::from(w) * f64::from(RES_SMOOTH_POLE));
                let q = round_register(f64::from(target) * f64::from(RES_SMOOTH_GAIN));
                trunc_f32(round_register(p + q))
            }
        };
        self.w = Some(w);
    }

    /// Advances `frames` engine frames at `period_frames` frames per pass (2 SY frames,
    /// `STRIP_PASS_FRAMES`), running the passes that fall in that span.
    #[inline]
    pub fn advance(&mut self, target: f32, frames: f32, period_frames: f32) {
        self.acc += frames;
        let period = period_frames.max(1.0);
        while self.acc >= period {
            self.acc -= period;
            self.pass(target);
        }
        if self.w.is_none() {
            self.pass(target);
        }
    }

    /// The `W28` word `FIX((w9 + 0.5) * 0.5 * 2^32)` (index in the top 7 bits, fraction below);
    /// `None` before the first pass.
    #[inline]
    pub fn w28_word(&self) -> Option<u32> {
        self.w.map(|w| {
            let sum = round_register(f64::from(w) + f64::from(0.5f32));
            fix_half_even(sum * W28_SCALE).clamp(0.0, f64::from(u32::MAX)) as u32
        })
    }

    /// Table position `W28 / 2^24` (`= 64 + 128 w9`), clipped to `0..=127.999`; `None` before the
    /// first pass.
    #[inline]
    pub fn position(&self) -> Option<f32> {
        self.w28_word()
            .map(|word| (f64::from(word) / 16_777_216.0).clamp(0.0, 127.999) as f32)
    }

    /// `w9` as an f64 (tests).
    pub fn word(&self) -> Option<f64> {
        self.w.map(f64::from)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const CSV: &str = include_str!("../../../../docs/research/data/synth-res-step.csv");

    fn target(knob: u32) -> f32 {
        (-0.5 + f64::from(knob) / 127.0) as f32
    }

    /// Oracle rows of one case: `(W28 word, strip word 9)` per pass.
    fn rows(first: u32, second: u32) -> Vec<(u32, u32)> {
        let hex = |s: &str| u32::from_str_radix(s.trim_start_matches("0x"), 16).unwrap();
        CSV.lines()
            .skip(1)
            .filter_map(|l| {
                let c: Vec<&str> = l.split(',').collect();
                (c[0].parse::<u32>().ok()? == first && c[1].parse::<u32>().ok()? == second)
                    .then(|| (hex(c[3]), hex(c[6])))
            })
            .collect()
    }

    /// Passes of one case whose `(W28, word 9)` differ from the oracle; `plain` runs the float32
    /// round-to-nearest formula instead of the 40-bit register form.
    fn mismatches(first: u32, second: u32, plain: bool) -> usize {
        let want = rows(first, second);
        assert_eq!(want.len(), 600);
        let mut s = ResonanceSmoother::centred();
        let mut w = 0.0f32;
        let mut bad = 0;
        for (n, (w28, w9)) in want.iter().enumerate() {
            let t = target(if n >= 100 { second } else { first });
            let got = if plain {
                w = w * RES_SMOOTH_POLE + RES_SMOOTH_GAIN * t;
                (w.to_bits(), None)
            } else {
                s.advance(t, 1.0, 1.0);
                ((s.word().unwrap() as f32).to_bits(), s.w28_word())
            };
            bad += usize::from(got.0 != *w9 || got.1.is_some_and(|x| x != *w28));
        }
        bad
    }

    #[test]
    fn native_smoother_equals_the_oracle_step_traces() {
        for (a, b) in [(20, 110), (110, 20), (64, 127)] {
            assert_eq!(mismatches(a, b, false), 0, "{a}->{b}");
        }
    }

    #[test]
    fn plain_float_rounding_misses_half_of_the_oracle_words() {
        assert!(mismatches(20, 110, true) > 100);
    }

    #[test]
    fn round_register_keeps_32_bits_and_rounds_to_even() {
        // 1 + 2^-32 is a tie between 1 and 1 + 2^-31: even keeps 1; 1 + 3 * 2^-32 rounds up.
        assert_eq!(round_register(1.0 + 2f64.powi(-32)), 1.0);
        assert_eq!(
            round_register(1.0 + 3.0 * 2f64.powi(-32)),
            1.0 + 2f64.powi(-30)
        );
        assert_eq!(round_register(-0.75), -0.75);
    }

    #[test]
    fn fix_rounds_half_to_even() {
        assert_eq!(fix_half_even(2.5), 2.0);
        assert_eq!(fix_half_even(3.5), 4.0);
        assert_eq!(fix_half_even(3.4999), 3.0);
    }

    #[test]
    fn a_step_glides_instead_of_jumping() {
        let mut s = ResonanceSmoother::centred();
        for _ in 0..50 {
            s.pass(target(64));
        }
        let before = s.position().unwrap();
        s.pass(target(127));
        let after = s.position().unwrap();
        assert!(after > before && after - before < 1.0, "{before} {after}");
        for _ in 0..3000 {
            s.pass(target(127));
        }
        assert!((s.position().unwrap() - 127.999).abs() < 1e-3);
    }

    #[test]
    fn first_pass_snaps_and_passes_follow_the_period() {
        let mut s = ResonanceSmoother::default();
        assert!(s.position().is_none());
        s.advance(target(127), 1.0, 2.0);
        assert!((s.position().unwrap() - 127.999).abs() < 1e-3);
        let mut s = ResonanceSmoother::centred();
        s.advance(0.5, 3.0, 2.0); // one pass, 1 frame left
        let one = s.position().unwrap();
        s.advance(0.5, 1.0, 2.0); // second pass
        assert!(s.position().unwrap() > one);
    }

    #[test]
    fn trunc_rounds_toward_zero() {
        let x = 0.1f64 + 1e-12;
        assert!(f64::from(trunc_f32(x)) <= x);
        assert!(f64::from(trunc_f32(-x)) >= -x);
        assert_eq!(trunc_f32(0.5), 0.5);
    }

    fn layer(smooth: bool) -> super::super::SynthLayer {
        let mut l = super::super::SynthLayer::new(48_000.0);
        l.fw_res_smooth = smooth;
        l.resonance = 0.2;
        l.note_on(60, 100);
        l
    }

    #[test]
    fn layer_glides_after_a_mid_note_knob_move_and_matches_before_it() {
        let (mut on, mut off) = (layer(true), layer(false));
        for _ in 0..9600 {
            on.render_frame();
            off.render_frame();
        }
        // settled: both sit on the firmware position of knob 0.2
        let settled = on.res_smoother.position().unwrap();
        assert!((settled - 128.0 * 0.2).abs() < 0.05, "{settled}");
        on.resonance = 0.9;
        off.resonance = 0.9;
        on.render_frame();
        off.render_frame();
        let one = on.res_smoother.position().unwrap();
        assert!(
            (one - settled).abs() < 0.5,
            "glide, not a jump: {settled} -> {one}"
        );
        for _ in 0..48_000 {
            on.render_frame();
        }
        let end = on.res_smoother.position().unwrap();
        assert!((end - 128.0 * 0.9).abs() < 0.05, "{end}");
    }

    #[test]
    fn flag_off_leaves_the_smoother_idle() {
        let mut l = layer(false);
        for _ in 0..100 {
            l.render_frame();
        }
        assert!(l.res_smoother.position().is_none());
    }
}
