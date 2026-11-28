//! Level of a note struck with the damper pedal down against the same note with the pedal up
//! (issue #679, D262): `piano_pedal_level` prints the ratio in dB per sound, note and velocity
//! for the default engine and for the legacy damper-stroke path. Derived numbers only.

use nord_core::piano::{NpnoSound, PianoLayer};
use std::sync::Arc;

const FS: f32 = 48_000.0;
/// Frames rendered before the note so the pedal-press noise has died away (800 ms).
const SETTLE: usize = 38_400;
/// Frames measured after the note-on (200 ms).
const WINDOW: usize = 9_600;

/// RMS (both channels) of the first [`WINDOW`] frames of a note, with the pedal up or down.
/// `legacy` clears `firmware_pedal_voices` (the pre-D262 damper-stroke path).
pub fn rms(sound: &Arc<NpnoSound>, pedal: bool, legacy: bool, note: u8, vel: u8) -> f64 {
    let mut layer = PianoLayer::new(FS);
    layer.set_sound(Some(sound.clone()));
    layer.firmware_pedal_voices = !legacy;
    layer.set_damper_pedal(pedal, 64);
    for _ in 0..SETTLE {
        layer.render_frame();
    }
    layer.note_on(note, vel);
    let mut sq = 0.0f64;
    for _ in 0..WINDOW {
        let f = layer.render_frame();
        sq += f64::from(f[0]).powi(2) + f64::from(f[1]).powi(2);
    }
    (sq / (2 * WINDOW) as f64).sqrt()
}

/// Pedal-down level over pedal-up level in dB (0 dB: same level).
pub fn ratio_db(sound: &Arc<NpnoSound>, legacy: bool, note: u8, vel: u8) -> f64 {
    let up = rms(sound, false, legacy, note, vel);
    let down = rms(sound, true, legacy, note, vel);
    20.0 * (down / up).log10()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::piano_voice_census::NOTES;

    /// A sound without a firmware level model plays the same one-voice path in both pedal
    /// states, so the helper reads 0 dB for either setting (the two-voice mechanism itself is
    /// pinned in `nord-core` `piano/pedal_voices.rs`).
    #[test]
    fn a_sound_without_a_level_model_reads_zero_db() {
        let sine: Vec<f32> = (0..24_000)
            .map(|i| 0.5 * (std::f32::consts::TAU * 261.625_56 * i as f32 / 48_000.0).sin())
            .collect();
        let snd = Arc::new(NpnoSound::new_synthetic("t", 60, &sine, 48_000.0));
        for legacy in [false, true] {
            let db = ratio_db(&snd, legacy, NOTES[13], 100);
            assert!(db.abs() < 1.0, "legacy={legacy}: {db} dB");
        }
    }
}
