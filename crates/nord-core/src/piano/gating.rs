//! Piano features the manual switches off for some piano types (opt-in
//! `PianoLayer::type_gating`, `--piano-type-gating`).
//!
//! EMPIRICAL (Nord Stage 4 manual p.25-26, not checked on hardware or firmware):
//! * String Res is off for `Sml` pianos and for the Electric type;
//! * Soft Release does not apply to the Clav type (Clavinet and Harpsichord).
//!
//! Type and size come from the `.npno` header (`category.rs`, `label.rs`). A sound without them
//! (synthetic, SFZ) is not gated. The stored program settings are never changed, only what sounds.
//! Not gated: Dyn Comp (needs the library version) and the Electric "damped" Soft Release (the
//! manual gives no time).

use super::label::PianoSize;
use super::{PianoCategory, PianoLayer};

impl PianoLayer {
    /// `(category, size)` of the loaded sound while gating is on.
    fn gating_facts(&self) -> (Option<PianoCategory>, Option<PianoSize>) {
        match (&self.sound, self.type_gating) {
            (Some(sound), true) => (sound.category, sound.size),
            _ => (None, None),
        }
    }

    /// `string_resonance_enabled` as it sounds on the loaded piano.
    pub(super) fn effective_string_res(&self) -> bool {
        let (category, size) = self.gating_facts();
        self.string_resonance_enabled
            && category != Some(PianoCategory::Electric)
            && size != Some(PianoSize::Small)
    }

    /// `soft_release` as it sounds on the loaded piano.
    pub(super) fn effective_soft_release(&self) -> bool {
        self.soft_release && self.gating_facts().0 != Some(PianoCategory::Clav)
    }
}

#[cfg(test)]
mod tests {
    use super::super::NpnoSound;
    use super::*;
    use std::sync::Arc;

    fn layer(category: Option<PianoCategory>, size: Option<PianoSize>, on: bool) -> PianoLayer {
        let mut sound = NpnoSound::new_synthetic("g", 60, &[0.2; 48_000], 48_000.0);
        sound.category = category;
        sound.size = size;
        let mut piano = PianoLayer::new(48_000.0);
        piano.set_sound(Some(Arc::new(sound)));
        piano.type_gating = on;
        piano.soft_release = true;
        piano
    }

    #[test]
    fn electric_and_small_pianos_have_no_string_resonance() {
        use PianoCategory::{Electric, Grand};
        assert!(!layer(Some(Electric), None, true).effective_string_res());
        assert!(!layer(Some(Grand), Some(PianoSize::Small), true).effective_string_res());
        assert!(layer(Some(Grand), Some(PianoSize::Large), true).effective_string_res());
        assert!(layer(None, None, true).effective_string_res());
        assert!(layer(Some(Electric), None, false).effective_string_res());
    }

    #[test]
    fn clav_type_ignores_soft_release() {
        use PianoCategory::{Clav, Grand};
        assert!(!layer(Some(Clav), None, true).effective_soft_release());
        assert!(layer(Some(Grand), None, true).effective_soft_release());
        assert!(layer(Some(Clav), None, false).effective_soft_release());
    }

    #[test]
    fn gated_render_differs_only_for_a_gated_piano() {
        let render = |category, on| {
            let mut piano = layer(Some(category), None, on);
            piano.note_on(60, 100);
            piano.set_damper_pedal(true, 64);
            let mut out = Vec::new();
            for frame in 0..9_600 {
                if frame == 2_400 {
                    piano.set_damper_pedal(false, 64);
                    piano.note_off(60);
                }
                let [l, r] = piano.render_frame();
                out.push((l.to_bits(), r.to_bits()));
            }
            out
        };
        let grand = PianoCategory::Grand;
        assert!(render(grand, true) == render(grand, false));
        let electric = PianoCategory::Electric;
        assert!(render(electric, true) != render(electric, false));
    }
}
