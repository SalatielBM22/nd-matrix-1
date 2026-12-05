//! Soft pedal (CC67) as the firmware plays it: the note is struck as if the key went down
//! softer, plus a measured level residual (D279).
//!
//! The firmware reads the pedal at the note-on only (a press after the strike changes nothing). A
//! note struck with the pedal down takes the stroke, level and rate word of the velocity 15 lower
//! (rate words equal the plain words of velocity - 15 at every sampled velocity from 45 to 120)
//! and a residual of whole steps of 1/60 octave on top of the level of that velocity.
//! `docs/research/pedals-firmware.md` s5, reproduced by `tools/arm_pedal_probe.py --preset
//! soft:V` against `plain:V`.

/// Velocity the soft pedal takes off the struck velocity.
/// VERIFIED: the rate words of a soft note equal the plain words of velocity - 15 at velocities
/// 45, 60, 75, 90, 105 and 120 (ARM run, note 60, Velvet Grand Med 6.1, `soft:V` vs `plain:V`).
pub const VELOCITY_SHIFT: u8 = 15;

/// Level residual of a soft note against the plain note of `velocity - 15`, in steps of 1/60 octave
/// (positive = quieter): `(struck velocity, steps)`.
/// VERIFIED at these six points (mean of the two note voices, note 60): `-60 log2(soft(v) /
/// plain(v - 15))` = -7.96, -1.98, +2.02, +3.99, +5.99, +7.99, rounded to whole steps. Below 45
/// and above 120 the end values are held, ASSUMED (the plain level of velocity 15 and of 112 was
/// not measured); other notes differ (note 84 at velocity 90 reads 29 steps in total against 42
/// at note 60), not modelled.
pub const RESIDUAL_STEPS: [(u8, f32); 6] = [
    (45, -8.0),
    (60, -2.0),
    (75, 2.0),
    (90, 4.0),
    (105, 6.0),
    (120, 8.0),
];

/// Steps per octave of the firmware level index.
/// VERIFIED: the piano level methods step by 1/60 octave (`tools/arm_piano_load.py`).
const STEPS_PER_OCTAVE: f32 = 60.0;

/// Flat amplitude scale of the legacy soft pedal.
/// ASSUMED: -2.4 dB, a plausible una corda figure that predates the ARM measurement (D279 flipped
/// the default to the firmware law; `--legacy-piano-soft-pedal` keeps this).
pub const LEGACY_SCALE: f32 = 0.76;

impl super::PianoLayer {
    /// Amplitude scale applied after the stroke level, with the pedal down: the firmware residual
    /// of the struck velocity (the velocity itself is shifted in `note_on_with_gain`), or the
    /// legacy flat 0.76 when `firmware_soft_pedal` is off; 1.0 with the pedal up.
    pub(super) fn una_corda_scale(&self) -> f32 {
        if !self.soft_pedal_down {
            1.0
        } else if self.firmware_soft_pedal {
            residual_gain(self.soft_struck_velocity)
        } else {
            LEGACY_SCALE
        }
    }
}

/// The velocity a soft-pedal note is struck with (at least 1).
pub fn effective_velocity(velocity: u8) -> u8 {
    velocity.saturating_sub(VELOCITY_SHIFT).max(1)
}

/// Residual in steps for the struck `velocity`, linear between the measured points.
pub fn residual_steps(velocity: u8) -> f32 {
    let v = f32::from(velocity);
    let (first, last) = (RESIDUAL_STEPS[0], RESIDUAL_STEPS[RESIDUAL_STEPS.len() - 1]);
    if v <= f32::from(first.0) {
        return first.1;
    }
    if v >= f32::from(last.0) {
        return last.1;
    }
    for pair in RESIDUAL_STEPS.windows(2) {
        let ((v0, s0), (v1, s1)) = (pair[0], pair[1]);
        if v <= f32::from(v1) {
            let t = (v - f32::from(v0)) / f32::from(v1 - v0);
            return s0 + t * (s1 - s0);
        }
    }
    last.1
}

/// Amplitude factor of the residual: `2^(-steps / 60)`.
pub fn residual_gain(velocity: u8) -> f32 {
    2.0f32.powf(-residual_steps(velocity) / STEPS_PER_OCTAVE)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Plain and soft voice levels `F15` measured on the ARM (mean of the two note voices).
    /// `(velocity, plain, soft)`; the plain level of velocity - 15 is the next-lower row.
    const MEASURED: [(u8, f32, f32); 7] = [
        (30, 0.08305, 0.05230),
        (45, 0.13870, 0.09105),
        (60, 0.20073, 0.14190),
        (75, 0.24570, 0.19610),
        (90, 0.38110, 0.234625),
        (105, 0.50290, 0.35565),
        (120, 0.65605, 0.45855),
    ];

    #[test]
    fn the_velocity_is_shifted_by_15_and_never_below_1() {
        assert_eq!(effective_velocity(90), 75);
        assert_eq!(effective_velocity(120), 105);
        assert_eq!(effective_velocity(15), 1);
        assert_eq!(effective_velocity(1), 1);
        assert_eq!(effective_velocity(127), 112);
    }

    #[test]
    fn the_residual_table_reproduces_the_measured_level_pairs() {
        // soft(v) / plain(v - 15) from the ARM run, as steps of 1/60 octave
        for pair in MEASURED.windows(2) {
            let (_, plain_lower, _) = pair[0];
            let (v, _, soft) = pair[1];
            let measured = -60.0 * (soft / plain_lower).log2();
            assert!(
                (residual_steps(v) - measured).abs() < 0.1,
                "velocity {v}: table {} vs measured {measured}",
                residual_steps(v)
            );
        }
    }

    #[test]
    fn the_residual_is_held_beyond_the_measured_ends_and_interpolated_between() {
        assert_eq!(residual_steps(1), -8.0);
        assert_eq!(residual_steps(127), 8.0);
        assert!((residual_steps(67) - (-2.0 + 4.0 * 7.0 / 15.0)).abs() < 1e-5);
        assert!(residual_gain(90) < 1.0 && residual_gain(45) > 1.0);
        assert!((residual_gain(90) - 2.0f32.powf(-4.0 / 60.0)).abs() < 1e-6);
    }

    #[test]
    fn the_total_soft_offset_stays_in_the_measured_1_9_to_4_3_db_band_at_note_60() {
        // total = plain(v) / soft(v) from the rows: steps 20 .. 43 of 1/60 octave at velocity 60..127
        for &(v, plain, soft) in &MEASURED[2..] {
            let steps = 60.0 * (plain / soft).log2();
            let db = 6.0206 * steps / 60.0;
            assert!((1.8..=4.4).contains(&db), "velocity {v}: {db} dB");
        }
    }

    use crate::piano::PianoLayer;

    fn amp_of(soft: bool, firmware: bool, velocity: u8) -> f32 {
        let mut p = PianoLayer::new(48_000.0);
        p.firmware_soft_pedal = firmware;
        if soft {
            p.set_soft_pedal(true, 64);
        }
        p.note_on(60, velocity);
        p.voice_excitation_for_test(60).unwrap().0
    }

    #[test]
    fn a_soft_note_is_the_plain_note_of_velocity_minus_15_times_the_measured_residual() {
        // ARM run: soft velocity 90 = plain velocity 75 (rate words) and 4 steps quieter
        let ratio = amp_of(true, true, 90) / amp_of(false, true, 75);
        assert!((ratio - 2.0f32.powf(-4.0 / 60.0)).abs() < 1e-4, "{ratio}");
        // soft velocity 45 is 8 steps louder than the plain note of velocity 30
        let ratio = amp_of(true, true, 45) / amp_of(false, true, 30);
        assert!((ratio - 2.0f32.powf(8.0 / 60.0)).abs() < 1e-4, "{ratio}");
    }

    #[test]
    fn the_legacy_flag_keeps_the_flat_076_scale() {
        let ratio = amp_of(true, false, 90) / amp_of(false, false, 90);
        assert!((ratio - 0.76).abs() < 1e-5, "{ratio}");
        // and the two laws differ at every measured velocity of the run
        for v in [60u8, 90, 120] {
            assert!((amp_of(true, true, v) - amp_of(true, false, v)).abs() > 1e-4);
        }
    }

    #[test]
    fn the_pedal_acts_at_the_note_on_only() {
        let mut p = PianoLayer::new(48_000.0);
        p.note_on(60, 90);
        let before = p.voice_excitation_for_test(60).unwrap().0;
        p.set_soft_pedal(true, 64);
        assert_eq!(p.voice_excitation_for_test(60).unwrap().0, before);
        p.set_soft_pedal(false, 64);
        p.note_on(64, 90);
        let plain = amp_of(false, true, 90);
        assert_eq!(p.voice_excitation_for_test(64).unwrap().0, plain);
    }
}
