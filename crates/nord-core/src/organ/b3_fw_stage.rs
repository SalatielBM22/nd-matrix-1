//! B3 firmware stage on the layer: the generator `0x121BBE` and processor `0x121E2B` at the DSP
//! rate (opt-in, `--b3-processor on`).
//!
//! Spec: `docs/specs/organ-engine.md` section 3.1.9, research `docs/research/b3-stage-fw.md`. The
//! stage is the [`super::b3_bass_stage::B3BassStage`] machine with the B3 processor rows, the model
//! 0 install delta and the B3 key-down table ([`super::b3_fw_keys`]); it replaces the drawbar sum
//! and the processor tail of a `B3` layer that is not in Bass mode. Percussion is whatever the
//! key-down writes into window 2 (always on in the table); the percussion envelope of the legacy
//! path is not applied (ASSUMED, to be compared with the oracle).

use super::b3_bass_fw::{from_env, BassImage};
use super::b3_bass_stage::B3BassStage;
use super::{OrganLayer, OrganModel, ToneWheelSource};

/// Gain of the layer output of the stage over the oracle level of `0x121E2B`.
///
/// EMPIRICAL: the legacy tail path (`ToneWheelSource::B3Wheels` with `b3_tail`) plays single keys
/// 1.65 to 1.85 times (mean 1.76, +4.9 dB) the line amplitude of the oracle on the same ARM key
/// words (measured on the layer render: 16 ft and 8 ft of key 60, 8 ft of keys 36 and 84, test
/// `the_layer_stage_sits_at_the_tail_level_within_one_db`). The output level law `K`
/// (`output_level.rs`) was fitted to the hardware clips with the tail, so the stage keeps the tail
/// level; the missing gain lives after `0x121E2B` (OQ16, the Leslie chain, D286), not in the stage.
/// Without it the `organ_b3` clip reads -7.6 dB under the hardware RMS (tail -0.7 dB).
pub(super) const STAGE_FIT: f32 = 1.76;

impl OrganLayer {
    /// Switches the B3 processor stage (setup time: allocates the stage on first use). Needs the
    /// user's OS update file (`NS4_WAVE_TABLES` or the saved app setting, D128); without it the
    /// stage is not built and the layer plays the stage-off model (D22). Turning it on selects the
    /// plain wheel tables (no B3 tail).
    pub fn set_b3_processor(&mut self, on: bool) {
        let image = if on && self.b3_fw.is_none() {
            from_env().ok().flatten()
        } else {
            None
        };
        self.set_b3_processor_with(on, image.as_deref());
    }

    /// [`Self::set_b3_processor`] with an explicit image (`None`: no OS update file).
    pub(super) fn set_b3_processor_with(&mut self, on: bool, image: Option<&BassImage>) {
        self.b3_fw_processor = on;
        if on {
            if let (None, Some(image)) = (&self.b3_fw, image) {
                self.b3_fw = Some(Box::new(B3BassStage::new_b3(image)));
            }
            if self.b3_fw.is_some() {
                self.set_b3_tail(false);
            }
        }
    }

    /// `true` when the firmware B3 stage exists (the OS update file was read).
    pub fn b3_firmware_loaded(&self) -> bool {
        self.b3_fw.is_some()
    }

    /// Whether the B3 processor stage is switched on (`--b3-processor on`).
    pub fn b3_processor_on(&self) -> bool {
        self.b3_fw_processor
    }

    /// `true` when the stage replaces the drawbar sum of this layer.
    pub(super) fn b3_fw_active(&self) -> bool {
        self.b3_fw_processor
            && self.b3_fw.is_some()
            && self.model == OrganModel::B3
            && !self.b3_bass_mode
            && !self.b3_tail
            && self.effective_tone_source() == ToneWheelSource::B3Wheels
    }

    /// `true` while the stage still carries signal.
    pub(super) fn b3_fw_sounding(&self) -> bool {
        self.b3_fw_active() && self.b3_fw.as_ref().is_some_and(|b| b.active())
    }

    /// Key event hook of `note_on` / `note_off`.
    pub(super) fn b3_fw_key(&mut self, note: usize, down: bool) {
        let oct = i32::from(self.octave_shift.clamp(-2, 2)) * 12;
        if let Some(b) = self.b3_fw.as_mut() {
            if down {
                b.note_on(note, note as i32 + oct);
            } else {
                b.note_off(note);
            }
        }
    }

    /// Output of the stage (level law of the B3 weight path).
    pub(super) fn sum_b3_fw(&mut self) -> f32 {
        let level = STAGE_FIT * super::b3_weights::DRY_GAIN * self.level_law().bus_gain();
        let fs = self.sample_rate;
        let drawbars = *self.active_drawbars();
        level
            * self.b3_fw.as_mut().map_or(0.0, |b| {
                b.set_registration(&drawbars, false);
                b.process(fs)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::super::b3_bass_fw::synthetic_image;
    use super::*;

    #[test]
    fn without_an_image_the_stage_is_not_built_and_the_switch_is_remembered() {
        let mut o = OrganLayer::new(48_000.0);
        o.set_b3_processor_with(true, None);
        assert!(o.b3_processor_on() && !o.b3_firmware_loaded() && !o.b3_fw_active());
        o.set_b3_processor_with(false, None);
        assert!(!o.b3_processor_on());
    }

    #[test]
    fn a_synthetic_image_builds_the_b3_stage_and_selects_the_plain_wheels() {
        let mut o = OrganLayer::new(48_000.0);
        o.set_b3_processor_with(true, Some(&synthetic_image()));
        assert!(o.b3_firmware_loaded());
        assert!(o.b3_fw.as_ref().is_some_and(|b| b.is_b3));
    }

    /// A drawbar move after the key-down reaches the machine DM words (held keys are replayed).
    #[test]
    fn a_drawbar_move_while_a_key_is_held_updates_the_window_words() {
        let mut b = B3BassStage::new_b3(&synthetic_image());
        b.set_registration(&[8, 0, 0, 0, 0, 0, 0, 0, 0], false);
        b.note_on(60, 60);
        let word = |b: &B3BassStage| b.machine().rd(0x9_51F1 + 12);
        let full = word(&b);
        assert_ne!(
            f32::from_bits(full),
            0.0,
            "16 ft at level 8 writes window 1"
        );
        b.set_registration(&[0, 0, 0, 0, 0, 0, 0, 0, 0], false);
        assert_eq!(f32::from_bits(word(&b)), 0.0, "level 0 removes it");
        b.set_registration(&[4, 0, 0, 0, 0, 0, 0, 0, 0], false);
        let half = f32::from_bits(word(&b));
        assert!(
            half > 0.0 && half < f32::from_bits(full),
            "level 4 sits between"
        );
    }
}
