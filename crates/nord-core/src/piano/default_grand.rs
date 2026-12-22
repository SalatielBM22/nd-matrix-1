//! The synthetic instrument a [`super::PianoLayer`] plays until a piano library is loaded.

use std::sync::Arc;

use super::NpnoSound;
use crate::per_rate::PerRate;

/// Root note of the placeholder stroke.
const ROOT_KEY: u8 = 60;

/// 1.5 s of a decaying four-partial C4 at `fs`.
///
/// ASSUMED: a placeholder tone, no hardware source; it only keeps an unloaded layer audible.
fn synthesize(fs: f32) -> NpnoSound {
    let pcm_len = (fs * 1.5) as usize;
    let mut pcm = Vec::with_capacity(pcm_len);
    for n in 0..pcm_len {
        let t = n as f32 / fs;
        let decay = (-3.0 * t).exp();
        let sample = ((2.0 * std::f32::consts::PI * 261.63 * t).sin()
            + 0.5 * (2.0 * std::f32::consts::PI * 523.25 * t).sin()
            + 0.25 * (2.0 * std::f32::consts::PI * 784.88 * t).sin()
            + 0.125 * (2.0 * std::f32::consts::PI * 1046.50 * t).sin())
            * decay
            * 0.4;
        pcm.push(sample);
    }
    NpnoSound::new_synthetic("Default Synthetic Grand", ROOT_KEY, &pcm, fs)
}

/// The instrument of rate `fs`, shared by both piano layers of every engine (D478).
pub(super) fn shared(fs: f32) -> Arc<NpnoSound> {
    static SOUNDS: PerRate<NpnoSound> = PerRate::new();
    SOUNDS.get(u64::from(fs.to_bits()), || synthesize(fs))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layers_of_one_rate_share_the_instrument() {
        let a = super::super::PianoLayer::new(48_000.0);
        let b = super::super::PianoLayer::new(48_000.0);
        let c = super::super::PianoLayer::new(96_000.0);
        let sound = |l: &super::super::PianoLayer| Arc::clone(l.sound.as_ref().unwrap());
        assert!(Arc::ptr_eq(&sound(&a), &sound(&b)));
        assert!(!Arc::ptr_eq(&sound(&a), &sound(&c)));
        assert_eq!(*sound(&a), synthesize(48_000.0));
    }
}
