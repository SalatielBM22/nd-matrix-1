//! Rotary ANGLE (Shift + STOP MODE): where the horn and rotor rest once the rotary is stopped.
//!
//! Manual p.53: with STOP MODE active, `ANGLE` picks one of a list of positions so the rotor and
//! horn always stop at the same place; the default `Free` leaves the stop position to chance.
//! Course video ORG 10:08-10:22 shows the list `Free`, `1: Front Center`, `2: Front Left`,
//! `4: Back Left`, `6: Back Center` (`docs/research/dsoundman-course-findings.md`).

use std::f32::consts::{PI, TAU};

/// Number of stop positions after `Free` (value `0`).
pub const STOP_ANGLE_COUNT: u8 = 6;

/// Display text of each stop angle, index `0` = `Free`.
///
/// VERIFIED: the six position names = the ARM pointer table `0xC02C01C4` in this order, shown as
/// `%d: %s` with `Free` for `0`; checked by `python tools/arm_rotor_stop.py
/// target/fw_unpacked/bank0_CODE.bin`, exact (`docs/research/organ-rotor-stop.md`).
pub const STOP_ANGLE_LABELS: [&str; 7] = [
    "Free",
    "1: Front Center",
    "2: Front Left",
    "3: Front Right",
    "4: Back Left",
    "5: Back Right",
    "6: Back Center",
];

/// Rest angle of each position from `1: Front Center`, in 1/128 of a turn, positive to the left.
///
/// VERIFIED: the ARM pairs `(horn, rotor)` at `0xC02C01EC + 8 (p - 1)` are `56, 72, 40, 104, 8,
/// 120` for `p = 1..6` (horn equals rotor), and `0xC02098A4` sends `value << 25`, so 128 units are
/// one turn of the `u32` rotor phase. Checked by `python tools/arm_rotor_stop.py`, exact.
const STOP_ANGLE_UNITS: [i8; 6] = [0, 16, -16, 48, -48, 64];

/// Rest phase (radians) of the rotor for each angle, index `0` unused (`Free`).
///
/// Phase `0` points the horn at the microphone (the Doppler delay is minimal and the beam gain
/// maximal there, `rotary.rs`); positive phase swings to the left. The offsets between positions
/// are [`STOP_ANGLE_UNITS`] (VERIFIED). ASSUMED: that the hardware's `1: Front Center` is this
/// model's phase `0` (by its name; the firmware value is 56 in the DSP's own phase frame).
pub const STOP_ANGLE_RAD: [f32; 7] = {
    let mut t = [0.0; 7];
    let mut i = 0;
    while i < STOP_ANGLE_UNITS.len() {
        t[i + 1] = STOP_ANGLE_UNITS[i] as f32 * (TAU / 128.0);
        i += 1;
    }
    t
};

/// Clamp a raw index to `0..=STOP_ANGLE_COUNT` (`0` = `Free`).
pub fn clamp_stop_angle(i: u8) -> u8 {
    i.min(STOP_ANGLE_COUNT)
}

/// Label of a stop angle index (out of range clamps to the last entry).
pub fn stop_angle_label(i: u8) -> &'static str {
    STOP_ANGLE_LABELS[usize::from(clamp_stop_angle(i))]
}

/// One step of a phase easing toward the angle `target`, along the shortest arc.
///
/// `k` is the per-sample blend (`0.0..=1.0`). Allocation free.
#[inline]
pub fn ease_phase(phase: f32, target: f32, k: f32) -> f32 {
    let mut d = (target - phase) % TAU;
    if d > PI {
        d -= TAU;
    } else if d < -PI {
        d += TAU;
    }
    (phase + d * k.clamp(0.0, 1.0)).rem_euclid(TAU)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_cover_free_and_six_positions() {
        assert_eq!(STOP_ANGLE_LABELS.len(), usize::from(STOP_ANGLE_COUNT) + 1);
        assert_eq!(stop_angle_label(0), "Free");
        assert_eq!(stop_angle_label(1), "1: Front Center");
        assert_eq!(stop_angle_label(6), "6: Back Center");
        assert_eq!(stop_angle_label(200), "6: Back Center");
        assert_eq!(clamp_stop_angle(9), 6);
    }

    #[test]
    fn rest_angles_are_the_firmware_ones() {
        let deg = STOP_ANGLE_RAD.map(|r| r.to_degrees().round() as i32);
        assert_eq!(deg, [0, 0, 45, -45, 135, -135, 180]);
    }

    #[test]
    fn easing_takes_the_short_way_round_and_converges() {
        // from 350 deg to 10 deg is a 20 deg step forward, not 340 back
        let p = ease_phase(350.0_f32.to_radians(), 10.0_f32.to_radians(), 0.5);
        let want = 0.0_f32;
        let e = (p - want).rem_euclid(TAU);
        assert!(e.min(TAU - e) < 1e-4, "p={p}");
        let mut p = 1.0;
        for _ in 0..200 {
            p = ease_phase(p, 3.0, 0.1);
        }
        assert!((p - 3.0).abs() < 1e-3);
    }
}
