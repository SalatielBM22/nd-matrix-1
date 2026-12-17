//! The per-pass resonance smoother of the ORG core 2 synth strip (opt-in `--synth-res-smooth`).
//!
//! The ARM writes `kFltRes` as the float `w = knob / 127 - 0.5` into the layer common word 7. The
//! pass (`0x1260BC..0x1261CC`) moves the strip word 10 toward it once per pass,
//! `w10 <- 0.995 w10 + 0.005 w`, and the stage position is `W28 = 64 + 128 w10` table indexes
//! (`docs/research/synth-filter-links.md` s2, `docs/research/synth-res-smoother.md`). A knob move
//! during a note therefore glides with a time constant of about 200 passes (about 19 ms at the
//! SY frame rate) instead of stepping. The settled map is `resonance_position`.
//!
//! Spec: `docs/specs/synth-engine.md` s4.6. Golden: `docs/research/data/synth-res-step.csv`.

use super::fw_filter_law::{RES_POSITION_CENTRE, RES_POSITION_SPAN};

/// VERIFIED: smoother pole, float word `0.995` (`0x3F7EB852`); the oracle `W28` of three knob steps
/// (`tools/synth_filter_links.py res-step`) equals the model to 1.9e-6 index
/// (`tests::native_smoother_equals_the_oracle_step_traces`).
pub const RES_SMOOTH_POLE: f32 = 0.995;
/// VERIFIED: smoother input gain `0.005` (same oracle traces).
pub const RES_SMOOTH_GAIN: f32 = 0.005;

/// Resonance smoother state of one layer (the firmware keeps one `w10` per strip; all strips see
/// the same target, so one state per layer is equal).
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ResonanceSmoother {
    /// `w10`; `None` until the first pass, which snaps to the target (a layer that has been idle
    /// for seconds has settled).
    w: Option<f32>,
    /// Engine frames accumulated toward the next pass.
    acc: f32,
}

/// Rounds the f64 value toward zero to the nearest float32 at or below its magnitude.
#[inline]
fn trunc_f32(x: f64) -> f32 {
    let f = x as f32;
    if f64::from(f).abs() > x.abs() {
        f32::from_bits(f.to_bits() - 1)
    } else {
        f
    }
}

impl ResonanceSmoother {
    /// State of the firmware at boot (`w10 = 0`, position 64), the oracle start.
    pub fn centred() -> Self {
        Self {
            w: Some(0.0),
            acc: 0.0,
        }
    }

    /// One firmware pass toward `target` (`knob / 127 - 0.5`). EMPIRICAL form: the sum of products
    /// is exact in f64 and truncated once to float32; round to nearest per operation is 3e-4
    /// index off the oracle, this form 1.9e-6.
    #[inline]
    pub fn pass(&mut self, target: f32) {
        let w = match self.w {
            None => target,
            Some(w) => trunc_f32(
                f64::from(w) * f64::from(RES_SMOOTH_POLE)
                    + f64::from(RES_SMOOTH_GAIN) * f64::from(target),
            ),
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

    /// Table position `64 + 128 w10`, clipped to `0..=127.999`; `None` before the first pass.
    #[inline]
    pub fn position(&self) -> Option<f32> {
        self.w
            .map(|w| (RES_POSITION_CENTRE + RES_POSITION_SPAN * w).clamp(0.0, 127.999))
    }

    /// `w10` as an f64 (tests).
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

    /// Oracle rows of one case: `(oracle position, ..)` per pass.
    fn rows(first: u32, second: u32) -> Vec<f64> {
        CSV.lines()
            .skip(1)
            .filter_map(|l| {
                let c: Vec<&str> = l.split(',').collect();
                (c[0].parse::<u32>().ok()? == first && c[1].parse::<u32>().ok()? == second)
                    .then(|| c[4].parse().unwrap())
            })
            .collect()
    }

    fn run(first: u32, second: u32, plain: bool) -> f64 {
        let want = rows(first, second);
        assert_eq!(want.len(), 600);
        let mut s = ResonanceSmoother::centred();
        let mut w = 0.0f32;
        let mut worst = 0.0f64;
        for (n, o) in want.iter().enumerate() {
            let t = target(if n >= 100 { second } else { first });
            let pos = if plain {
                w = w * RES_SMOOTH_POLE + RES_SMOOTH_GAIN * t;
                64.0 + 128.0 * f64::from(w)
            } else {
                s.advance(t, 1.0, 1.0);
                64.0 + 128.0 * s.word().unwrap()
            };
            worst = worst.max((pos - o).abs());
        }
        worst
    }

    #[test]
    fn native_smoother_equals_the_oracle_step_traces() {
        for (a, b) in [(20, 110), (110, 20), (64, 127)] {
            let e = run(a, b, false);
            assert!(e < 2.5e-6, "{a}->{b}: {e}");
        }
    }

    #[test]
    fn plain_float_rounding_is_two_orders_worse_than_the_fused_truncated_form() {
        assert!(run(20, 110, true) > 5e-5);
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
