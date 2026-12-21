//! Sample preset of a layer (manual p.29): a normal sample load resets the Amp envelope and
//! velocity, opens the filter, silences the LFO and sets the vibrato rate. KEEP EDITS (Waveform
//! held while turning CAT / SAMPLE) skips it. The Amp and vibrato values are the sample's own
//! `\0sty` words (`nord_core::synth::SamplePreset`, EMPIRICAL); a sample without them takes the
//! `ASSUMED` fallback. The preset is applied when the sample has been decoded, so it belongs to the
//! layer the load went into whichever way it was started (dial, Program list, drawer); the engine
//! receives ordinary parameter edits.

use super::{SynthLayerUi, SynthUi};
use crate::audio::{SynthEdit, SynthParam, SynthTarget};
use nord_core::cbin::SampleStyle;
use nord_core::synth::sample_preset::{self as preset, SamplePreset};

impl SynthLayerUi {
    /// Writes the sample preset into the panel copy.
    pub fn apply_sample_preset(&mut self, p: &SamplePreset) {
        self.amp_env.attack = p.attack_sec;
        self.amp_env.decay = p.decay_sec;
        self.amp_env.release = p.release_sec;
        self.amp_vel = p.amp_velocity_setting;
        self.cutoff_hz = preset::PRESET_CUTOFF_HZ;
        self.resonance = 0.0;
        self.drive = 0;
        self.kb_track = 0;
        self.filter_env_amt = 0.0;
        self.filter_vel = false;
        self.lfo_amt = 0.0;
        self.vib_rate = p.vibrato_rate_hz;
    }
}

impl SynthUi {
    /// Applies the preset of `style` (`None`: the `ASSUMED` fallback) to layer `layer` only (never
    /// GROUP / SECTION EDIT: the preset belongs to the layer the sample went into) and queues the
    /// engine edits.
    pub(crate) fn apply_sample_preset(&mut self, layer: usize, style: Option<&SampleStyle>) {
        let layer = layer.min(2);
        let p = SamplePreset::resolve(style);
        self.layers[layer].apply_sample_preset(&p);
        let l = self.layers[layer].clone();
        let target = SynthTarget::Layer(layer as u8);
        for param in [
            SynthParam::AmpAttack(l.amp_env.attack),
            SynthParam::AmpDecay(l.amp_env.decay),
            SynthParam::AmpRelease(l.amp_env.release),
            SynthParam::AmpVelocity(p.amp_velocity()),
            SynthParam::Cutoff(l.cutoff_hz),
            SynthParam::Resonance(l.resonance),
            SynthParam::FilterDrive(l.drive_value()),
            SynthParam::KbTrack(l.kb_track),
            SynthParam::FilterEnvAmount(l.filter_env_amt),
            SynthParam::FilterEnvVelocity(0.0),
            SynthParam::LfoAmount(l.lfo_amt),
            SynthParam::VibratoRate(l.vib_rate),
            // last: a cutoff or type edit turns the filter on, the preset leaves it Off (p.29)
            SynthParam::FilterOn(false),
        ] {
            self.out.push(SynthEdit::Param(target, param));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn edited() -> SynthUi {
        let mut s = SynthUi::new();
        s.layer_mut().amp_env.release = 2.5;
        s.layer_mut().lfo_amt = 0.8;
        s.layer_mut().cutoff_hz = 400.0;
        s
    }

    fn style(amp_velocity: u8, release_knob: u8, vibrato_rate_raw: u8) -> SampleStyle {
        SampleStyle {
            amp_velocity,
            release_knob,
            vibrato_rate_raw,
        }
    }

    #[test]
    fn the_preset_writes_the_sample_values_and_sends_the_edits() {
        let mut s = edited();
        s.apply_sample_preset(0, Some(&style(1, 23, 43)));
        assert_eq!(s.layer().amp_env.release, 0.05);
        assert_eq!(s.layer().amp_vel, 1);
        assert_eq!(s.layer().lfo_amt, 0.0);
        assert_eq!(s.layer().cutoff_hz, preset::PRESET_CUTOFF_HZ);
        let sent: Vec<_> = s.take_edits();
        let t = SynthTarget::Layer(0);
        assert!(sent.contains(&SynthEdit::Param(t, SynthParam::AmpRelease(0.05))));
        assert!(sent.contains(&SynthEdit::Param(t, SynthParam::AmpVelocity(1.0 / 3.0))));
        assert!(sent.contains(&SynthEdit::Param(t, SynthParam::LfoAmount(0.0))));
        assert_eq!(
            sent.last(),
            Some(&SynthEdit::Param(t, SynthParam::FilterOn(false))),
            "the filter is bypassed after its knobs are written"
        );
    }

    #[test]
    fn a_sample_without_a_style_takes_the_assumed_fallback() {
        let mut s = edited();
        s.apply_sample_preset(0, None);
        assert_eq!(s.layer().amp_env.release, preset::PRESET_AMP_RELEASE_SEC);
        assert_eq!(s.layer().amp_vel, 3);
        assert_eq!(s.layer().vib_rate, preset::PRESET_VIBRATO_RATE_HZ);
    }

    #[test]
    fn the_preset_goes_to_the_loaded_layer_even_when_grouped_or_unfocused() {
        let mut s = edited();
        s.section_edit = true;
        s.apply_sample_preset(1, Some(&style(3, 72, 64)));
        assert_eq!(
            s.layers[1].amp_env.release,
            nord_core::cbin::presets::ENV_RELEASE_MS_TABLE[72] / 1000.0
        );
        assert_eq!(s.layers[1].amp_vel, 3);
        assert_eq!(s.layers[0].amp_env.release, 2.5, "focused layer untouched");
        assert_eq!(s.layers[2].amp_env, SynthLayerUi::default().amp_env);
        let sent = s.take_edits();
        assert!(sent
            .iter()
            .all(|e| matches!(e, SynthEdit::Param(SynthTarget::Layer(1), _))));
    }

    #[test]
    fn turning_the_sample_dial_queues_a_load_and_sends_no_preset_yet() {
        let mut s = SynthUi::new();
        s.samples.set_catalog(&["Samp Lib/Bass/Slap.nsmp4".into()]);
        s.layer_mut().sample_mode = true;
        s.layer_mut().lfo_amt = 0.8;
        s.turn_dial(2, 1, false);
        assert_eq!(s.samples.take_requests().len(), 1);
        assert_eq!(s.layer().lfo_amt, 0.8, "applied when the sample is decoded");
        assert!(s.take_edits().is_empty());
    }
}
