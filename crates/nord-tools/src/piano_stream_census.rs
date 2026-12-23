//! Census of the factory pianos at the stream edges and the step limit, behind
//! `piano_stream_census` (`docs/research/piano-stream-edges.md`).

use nord_core::organ::FIRMWARE_FRAME_RATE_HZ;
use nord_core::piano::q31_kernel::{SmpKernel, PHASES, Y_PER_UNIT};
use nord_core::piano::stream_edge::{HwStream, HISTORY};

/// VERIFIED: decoded samples per second of a factory `.npno` stroke (`NPNO_SAMPLE_RATE_HZ`).
const STROKE_RATE_HZ: f64 = nord_core::cbin::piano_sample::NPNO_SAMPLE_RATE_HZ as f64;

/// One channel of a decoded stroke.
pub struct StrokeData<'a> {
    pub pcm: &'a [f32],
    pub init: [i16; HISTORY],
    pub loop_points: Option<(usize, usize)>,
}

/// Source samples per DSP frame of `semitones` above the root: the SMP loop decodes one sample
/// per frame, so a value above 1 cannot be played.
pub fn step_per_frame(semitones: f64) -> f64 {
    (semitones / 12.0).exp2() * STROKE_RATE_HZ / FIRMWARE_FRAME_RATE_HZ
}

/// Counts over strokes (channels) and mapped keys.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Census {
    pub strokes: usize,
    /// Strokes whose record history is not all zero.
    pub history_nonzero: usize,
    /// Largest history value (`y` units).
    pub history_max: i32,
    /// Largest difference in the first two output positions between the hardware taps and the
    /// edge repeat, in `y` units.
    pub start_diff_max: f32,
    pub looped: usize,
    /// Looped strokes whose four samples before the loop end differ from those before the loop
    /// start (the re-decode after a wrap would then drift).
    pub loop_history_mismatch: usize,
    /// Looped strokes whose four samples after the loop end differ from those after the start.
    pub loop_seam_mismatch: usize,
    /// Largest difference between a seam position read linearly and read with the wrap (`y`).
    pub loop_diff_max: f32,
    pub keys: usize,
    /// Mapped keys whose step exceeds 1 at unbent pitch / with the pitch stick up 2 semitones.
    pub over_step: usize,
    pub over_step_bent: usize,
    /// The same with the stick up and the master tune at its upper end (+50 cents).
    pub over_step_tuned: usize,
    /// Highest mapped key above its root, in semitones including the per-key tuning.
    pub semitones_max: f64,
}

/// Largest output difference of the kernel over all phases for two sets of taps, in `y` units.
fn tap_diff(a: &[f32; 6], b: &[f32; 6]) -> f32 {
    let k = SmpKernel::shared();
    (0..PHASES)
        .map(|p| (k.mac_f32(a, p) - k.mac_f32(b, p)).abs() * Y_PER_UNIT)
        .fold(0.0, f32::max)
}

impl Census {
    pub fn add_stroke(&mut self, s: &StrokeData<'_>) {
        if s.pcm.is_empty() {
            return;
        }
        self.strokes += 1;
        self.history_nonzero += usize::from(s.init.iter().any(|&v| v != 0));
        self.history_max = s
            .init
            .iter()
            .fold(self.history_max, |m, &v| m.max(i32::from(v).abs()));
        let hw = HwStream {
            pcm: s.pcm,
            history: s.init.map(|v| f32::from(v) / Y_PER_UNIT),
            loop_points: s.loop_points,
        };
        let plain = |n: usize| -> [f32; 6] {
            std::array::from_fn(|t| s.pcm[(n + t).saturating_sub(2).min(s.pcm.len() - 1)])
        };
        for n in 0..2.min(s.pcm.len()) {
            self.start_diff_max = self.start_diff_max.max(tap_diff(&hw.taps(n), &plain(n)));
        }
        let Some((ls, le)) = s.loop_points else {
            return;
        };
        if ls >= le || le > s.pcm.len() {
            return;
        }
        self.looped += 1;
        let before = |end: usize| s.pcm.get(end.saturating_sub(HISTORY)..end);
        self.loop_history_mismatch += usize::from(ls < HISTORY || before(ls) != before(le));
        let after = |start: usize| (0..HISTORY).map(move |k| s.pcm.get(start + k));
        self.loop_seam_mismatch += usize::from(!after(ls).eq(after(le)));
        for n in le.saturating_sub(3)..le {
            self.loop_diff_max = self.loop_diff_max.max(tap_diff(&hw.taps(n), &plain(n)));
        }
    }

    pub fn add_key(&mut self, key: u8, root: u8, tune_cents: i8) {
        let semitones = f64::from(key) - f64::from(root) + f64::from(tune_cents) / 100.0;
        if self.keys == 0 || semitones > self.semitones_max {
            self.semitones_max = semitones;
        }
        self.keys += 1;
        self.over_step += usize::from(step_per_frame(semitones) > 1.0);
        self.over_step_bent += usize::from(step_per_frame(semitones + 2.0) > 1.0);
        self.over_step_tuned += usize::from(step_per_frame(semitones + 2.5) > 1.0);
    }

    pub fn merge(&mut self, o: &Self) {
        if o.keys > 0 && (self.keys == 0 || o.semitones_max > self.semitones_max) {
            self.semitones_max = o.semitones_max;
        }
        self.strokes += o.strokes;
        self.history_nonzero += o.history_nonzero;
        self.history_max = self.history_max.max(o.history_max);
        self.start_diff_max = self.start_diff_max.max(o.start_diff_max);
        self.looped += o.looped;
        self.loop_history_mismatch += o.loop_history_mismatch;
        self.loop_seam_mismatch += o.loop_seam_mismatch;
        self.loop_diff_max = self.loop_diff_max.max(o.loop_diff_max);
        self.keys += o.keys;
        self.over_step += o.over_step;
        self.over_step_bent += o.over_step_bent;
        self.over_step_tuned += o.over_step_tuned;
    }

    pub fn line(&self) -> String {
        format!(
            "channels {} hist_nonzero {} hist_max {} start_diff {:.1} looped {} loop_hist_mismatch {} \
             loop_seam_mismatch {} loop_diff {:.1} keys {} semitones_max {:.2} over_step {} \
             over_step_bent {} over_step_tuned {}",
            self.strokes,
            self.history_nonzero,
            self.history_max,
            self.start_diff_max,
            self.looped,
            self.loop_history_mismatch,
            self.loop_seam_mismatch,
            self.loop_diff_max,
            self.keys,
            self.semitones_max,
            self.over_step,
            self.over_step_bent,
            self.over_step_tuned,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn unit(v: i32) -> f32 {
        v as f32 / Y_PER_UNIT
    }

    #[test]
    fn the_step_limit_is_3_7_semitones_above_the_root() {
        assert!(step_per_frame(0.0) < 0.81);
        assert!(step_per_frame(3.72) < 1.0 && step_per_frame(3.73) > 1.0);
    }

    #[test]
    fn stroke_counts_history_and_seam() {
        // A loop of period 4 is seamless: history and lookahead agree, and no tap differs.
        let pcm: Vec<f32> = (0..32).map(|i| unit([0, 90, 0, -90][i % 4])).collect();
        let mut c = Census::default();
        c.add_stroke(&StrokeData {
            pcm: &pcm,
            init: [0, -90, 0, 90],
            loop_points: Some((8, 24)),
        });
        assert_eq!((c.strokes, c.history_nonzero, c.history_max), (1, 1, 90));
        assert_eq!((c.looped, c.loop_history_mismatch), (1, 0));
        assert_eq!(c.loop_seam_mismatch, 0);
        assert!(c.loop_diff_max < 1e-3, "{}", c.loop_diff_max);
        assert!(c.start_diff_max > 1.0, "history differs from edge repeat");

        // Change one sample after the loop end: the seam and the taps differ, history does not.
        let mut broken = pcm.clone();
        broken[25] = unit(1000);
        let mut b = Census::default();
        b.add_stroke(&StrokeData {
            pcm: &broken,
            init: [0; 4],
            loop_points: Some((8, 24)),
        });
        assert_eq!((b.loop_history_mismatch, b.loop_seam_mismatch), (0, 1));
        assert!(b.loop_diff_max > 10.0);
        c.merge(&b);
        assert_eq!((c.strokes, c.looped, c.loop_seam_mismatch), (2, 2, 1));
    }

    #[test]
    fn keys_count_the_ones_above_the_step_limit() {
        let mut c = Census::default();
        c.add_key(60, 60, 0);
        c.add_key(63, 60, 0);
        c.add_key(65, 60, 0);
        assert_eq!((c.keys, c.over_step, c.over_step_bent), (3, 1, 2));
        assert_eq!(c.over_step_tuned, 2);
        assert_eq!(c.semitones_max, 5.0);
        let mut d = Census::default();
        d.add_key(40, 60, 0);
        d.merge(&c);
        assert_eq!((d.keys, d.semitones_max), (4, 5.0));
        assert!(d.line().contains("over_step 1"));
    }
}
