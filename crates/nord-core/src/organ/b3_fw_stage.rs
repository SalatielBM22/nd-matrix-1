//! B3 firmware stage on the layer: the generator `0x121BBE` and processor `0x121E2B` at the DSP
//! rate (opt-in, `--b3-processor on`).
//!
//! Spec: `docs/specs/organ-engine.md` section 3.1.9, research `docs/research/b3-stage-fw.md`. The
//! stage is the [`super::b3_bass_stage::B3BassStage`] machine with the B3 processor rows, the model
//! 0 install delta and the B3 key-down table ([`super::b3_fw_keys`]); it replaces the drawbar sum
//! and the processor tail of a `B3` layer that is not in Bass mode. Percussion is the firmware's:
//! the key-down weights of window 2, the coefficient block of the layer's settings and the gate
//! `DM 0xB44C2` of the held keys; the processor makes the partial, its envelope and the dry gain.
//! Single trigger only (ASSUMED: what the firmware does for Poly percussion is not measured).

use super::b3_bass_fw::{from_env, BassImage};
use super::b3_bass_stage::B3BassStage;
use super::{OrganLayer, OrganModel, ToneWheelSource};

impl OrganLayer {
    /// Switches the B3 processor stage (setup time: allocates the stage on first use). Needs the
    /// user's OS update file (`NS4_WAVE_TABLES` or the saved app setting, D128); without it the
    /// stage is not built and the layer plays the stage-off model (D22). Turning it on selects the
    /// plain wheel tables (no B3 tail).
    pub fn set_b3_processor(&mut self, on: bool) {
        if on && self.b3_fw.is_none() {
            self.b3_fw = self.parts.b3_fw.take();
            if let Some(stage) = self.b3_fw.as_mut() {
                stage.set_fast(self.b3_fw_fast);
            }
        }
        let image = if on && self.b3_fw.is_none() && self.parts.may_load() {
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
                let mut stage = B3BassStage::new_b3(image);
                stage.set_fast(self.b3_fw_fast);
                self.b3_fw = Some(Box::new(stage));
            }
            if self.b3_fw.is_some() {
                self.set_b3_tail(false);
            }
        }
    }

    /// Chooses the fast f64 routines of the B3 stage instead of the bit identical ones, which
    /// stay the default (`--b3-processor-fast on`): about six times less CPU for the stage.
    pub fn set_b3_processor_fast(&mut self, fast: bool) {
        self.b3_fw_fast = fast;
        if let Some(stage) = self.b3_fw.as_mut() {
            stage.set_fast(fast);
        }
    }

    /// Whether the fast B3 routines are chosen (`--b3-processor-fast on`).
    pub fn b3_processor_fast_on(&self) -> bool {
        self.b3_fw_fast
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
        let level = super::b3_weights::DRY_GAIN * self.level_law().bus_gain();
        let fs = self.sample_rate;
        let drawbars = *self.active_drawbars();
        let (on, fast, soft) = (
            self.percussion_enabled,
            self.percussion_fast_decay,
            self.percussion_soft,
        );
        let third = on && self.percussion_third_harmonic;
        level
            * self.b3_fw.as_mut().map_or(0.0, |b| {
                b.set_percussion(on, fast, soft);
                b.set_registration(&drawbars, third);
                b.process(fs)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::super::b3_bass_fw::synthetic_image;
    use super::*;

    #[test]
    fn the_fast_choice_is_off_by_default_and_reaches_a_stage_built_later() {
        let mut o = OrganLayer::new(48_000.0);
        assert!(!o.b3_processor_fast_on());
        o.set_b3_processor_fast(true);
        o.set_b3_processor_with(true, Some(&synthetic_image()));
        assert!(o.b3_processor_fast_on() && o.b3_firmware_loaded());
        let mut new = OrganLayer::new(48_000.0);
        new.swap_engine_owned(&mut o);
        assert!(
            new.b3_processor_fast_on(),
            "the choice stays with the engine"
        );
        new.set_b3_processor_fast(false);
        assert!(!new.b3_processor_fast_on());
    }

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

    /// The words the settings and the keys put in the coefficient block of the machine.
    #[test]
    fn percussion_settings_write_the_block_and_the_keys_drive_the_gate() {
        let mut b = B3BassStage::new_b3(&synthetic_image());
        let word = |b: &B3BassStage, a: u32| b.machine().rd(a);
        b.set_percussion(true, false, true);
        assert_eq!(word(&b, 0xB_44C0), 0x3F33_3332, "dry gain 0.7");
        assert_eq!(word(&b, 0xB_44BE), 0x3DA4_52F0, "soft, slow level");
        assert_eq!(word(&b, 0xB_44EB), 1.0f32.to_bits());
        b.note_on(60, 60);
        assert_eq!(word(&b, 0xB_44C2), 0, "gate closed while a key is held");
        assert_eq!(
            word(&b, 0xB_44B4),
            1.0f32.to_bits(),
            "idle stage: full envelope"
        );
        b.note_on(64, 64);
        b.note_off(60);
        assert_eq!(word(&b, 0xB_44C2), 0);
        b.note_off(64);
        assert_eq!(word(&b, 0xB_44C2), 0x3400_0000);
        b.set_percussion(false, true, true);
        assert_eq!(word(&b, 0xB_44BE), 0);
        assert_eq!(word(&b, 0xB_44C0), 1.0f32.to_bits());
        assert_eq!(word(&b, 0xB_44EB), 0);
    }

    fn line(x: &[f32], hz: f64, fs: f64) -> f64 {
        let (mut re, mut im) = (0.0, 0.0);
        for (n, v) in x.iter().enumerate() {
            let w = 0.5 - 0.5 * (std::f64::consts::TAU * n as f64 / x.len() as f64).cos();
            let p = std::f64::consts::TAU * hz * n as f64 / fs;
            re += w * f64::from(*v) * p.cos();
            im += w * f64::from(*v) * p.sin();
        }
        4.0 * (re * re + im * im).sqrt() / x.len() as f64
    }

    /// Key `note` with the 8 ft drawbar only on the stage: line at harmonic `h` over the 8 ft
    /// line, 50 to 250 ms, for the first key-down of an idle stage.
    fn harmonic_over_8_ft(image: &BassImage, percussion: bool, third: bool, h: f64) -> f64 {
        let mut o = OrganLayer::new(48_000.0);
        o.tonewheel_source = ToneWheelSource::B3Wheels;
        o.set_b3_processor_with(true, Some(image));
        o.rotary_enabled = false;
        o.key_click_enabled = false;
        o.drawbars = [0, 0, 8, 0, 0, 0, 0, 0, 0];
        o.percussion_enabled = percussion;
        o.percussion_third_harmonic = third;
        o.note_on(60);
        let x: Vec<f32> = (0..12_000).map(|_| o.render_frame()[0]).collect();
        let f0 = 440.0 * 2f64.powf(-9.0 / 12.0);
        line(&x[2_400..], h * f0, 48_000.0) / line(&x[2_400..], f0, 48_000.0)
    }

    /// The stage makes the partial itself, on the chosen harmonic, from the first key-down
    /// (charged envelope). Needs the OS update file.
    #[test]
    fn the_stage_plays_the_percussion_harmonic_from_the_first_key() {
        let Ok(Some(image)) = from_env() else { return };
        for (third, h, other) in [(false, 2.0, 3.0), (true, 3.0, 2.0)] {
            let off = harmonic_over_8_ft(&image, false, third, h);
            let on = harmonic_over_8_ft(&image, true, third, h);
            assert!(on > 0.5 && off < 0.05, "third {third}: off {off} on {on}");
            let wrong = harmonic_over_8_ft(&image, true, third, other);
            assert!(
                wrong < 0.05 * on,
                "third {third}: {wrong} on harmonic {other}"
            );
        }
    }
}
