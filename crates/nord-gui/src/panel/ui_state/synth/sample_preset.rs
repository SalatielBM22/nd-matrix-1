//! Sample preset of the focused layer (manual p.29): a normal sample load resets the Amp envelope
//! and velocity, opens the filter, silences the LFO and presets the vibrato rate. KEEP EDITS
//! (Waveform held while turning CAT / SAMPLE) skips it. The values are the `ASSUMED` constants of
//! `nord_core::synth::sample_preset`; the engine receives ordinary parameter edits.

use super::{SynthLayerUi, SynthUi};
use crate::audio::{SynthEdit, SynthParam, SynthTarget};
use nord_core::synth::sample_preset as preset;

impl SynthLayerUi {
    /// Writes the sample preset into the panel copy.
    pub fn apply_sample_preset(&mut self) {
        self.amp_env.attack = preset::PRESET_AMP_ATTACK_SEC;
        self.amp_env.decay = preset::PRESET_AMP_DECAY_SEC;
        self.amp_env.release = preset::PRESET_AMP_RELEASE_SEC;
        self.amp_vel = 3;
        self.cutoff_hz = preset::PRESET_CUTOFF_HZ;
        self.resonance = 0.0;
        self.drive = 0;
        self.kb_track = 0;
        self.filter_env_amt = 0.0;
        self.filter_vel = false;
        self.lfo_amt = 0.0;
        self.vib_rate = preset::PRESET_VIBRATO_RATE_HZ;
    }
}

impl SynthUi {
    /// Applies the sample preset to the focused layer only (never GROUP / SECTION EDIT: the preset
    /// belongs to the layer the sample goes into).
    pub(crate) fn apply_sample_preset(&mut self) {
        self.layer_mut().apply_sample_preset();
        let l = self.layer().clone();
        let target = SynthTarget::Layer(self.focus.min(2) as u8);
        for p in [
            SynthParam::AmpAttack(l.amp_env.attack),
            SynthParam::AmpDecay(l.amp_env.decay),
            SynthParam::AmpRelease(l.amp_env.release),
            SynthParam::AmpVelocity(preset::PRESET_AMP_VELOCITY),
            SynthParam::Cutoff(l.cutoff_hz),
            SynthParam::Resonance(l.resonance),
            SynthParam::FilterDrive(l.drive_value()),
            SynthParam::KbTrack(l.kb_track),
            SynthParam::FilterEnvAmount(l.filter_env_amt),
            SynthParam::FilterEnvVelocity(0.0),
            SynthParam::LfoAmount(l.lfo_amt),
            SynthParam::VibratoRate(l.vib_rate),
        ] {
            self.out.push(SynthEdit::Param(target, p));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn browsing() -> SynthUi {
        let mut s = SynthUi::new();
        s.samples.set_catalog(&[
            "Samp Lib/Bass/Slap.nsmp4".into(),
            "Samp Lib/Bass/Up.nsmp4".into(),
        ]);
        s.layer_mut().sample_mode = true;
        s.layer_mut().amp_env.release = 2.5;
        s.layer_mut().lfo_amt = 0.8;
        s.layer_mut().cutoff_hz = 400.0;
        s
    }

    #[test]
    fn a_normal_sample_load_applies_the_preset_and_sends_the_edits() {
        let mut s = browsing();
        s.turn_dial(2, 1, false);
        assert_eq!(s.layer().amp_env.release, preset::PRESET_AMP_RELEASE_SEC);
        assert_eq!(s.layer().lfo_amt, 0.0);
        assert_eq!(s.layer().cutoff_hz, preset::PRESET_CUTOFF_HZ);
        let sent: Vec<_> = s.take_edits();
        assert!(sent.contains(&SynthEdit::Param(
            SynthTarget::Layer(0),
            SynthParam::LfoAmount(0.0)
        )));
        assert!(sent.contains(&SynthEdit::Param(
            SynthTarget::Layer(0),
            SynthParam::AmpRelease(preset::PRESET_AMP_RELEASE_SEC)
        )));
    }

    #[test]
    fn keep_edits_and_a_load_that_changes_nothing_send_no_preset() {
        let mut s = browsing();
        s.tracker("synth.waveform").press(0);
        s.turn_dial(2, 1, false);
        assert_eq!(s.layer().amp_env.release, 2.5);
        assert_eq!(s.layer().lfo_amt, 0.8);
        assert!(s.take_edits().is_empty());
        let mut s = browsing();
        s.turn_dial(2, 9, false);
        s.layer_mut().lfo_amt = 0.5;
        s.turn_dial(2, 9, false); // already on the last sample: no load, no preset
        assert_eq!(s.layer().lfo_amt, 0.5);
    }

    #[test]
    fn the_preset_stays_on_the_focused_layer_even_when_grouped() {
        let mut s = browsing();
        s.section_edit = true;
        s.turn_dial(2, 1, false);
        assert_eq!(s.layers[1].lfo_amt, 0.0, "default stays");
        assert_eq!(s.layers[1].amp_env, SynthLayerUi::default().amp_env);
    }
}
