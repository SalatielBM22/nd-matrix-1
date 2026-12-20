//! Values the Modern UI Synth bay shows for the focused layer (manual p.27).
//!
//! `Stage4PanelState` keeps one set of `synth_*` fields: they describe layer A and follow program
//! loads. Layers B and C keep their own copy here, so a knob moved while B has the focus changes B
//! (the edits carry `SynthTarget::Layer`) and shows B's value afterwards. ASSUMED: a program load
//! does not fill B and C yet (the panel mirrors only layer A of a program), so they start at the
//! engine defaults until a knob is moved.

use crate::panel::Stage4PanelState;
use nord_core::synth::{FilterModel, SynthOscMode};

/// Knob and chip values of one Synth layer shown by the bay.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct SynthView {
    pub osc_mode: SynthOscMode,
    pub detune: f32,
    pub filter_model: FilterModel,
    pub cutoff: f32,
    pub resonance: f32,
    pub drive: f32,
    pub attack: f32,
    pub decay: f32,
    pub release: f32,
}

impl SynthView {
    /// Layer A: the panel state's `synth_*` fields.
    pub fn from_state(s: &Stage4PanelState) -> Self {
        Self {
            osc_mode: s.synth_osc_mode,
            detune: s.synth_detune,
            filter_model: s.synth_filter_model,
            cutoff: s.synth_cutoff,
            resonance: s.synth_resonance,
            drive: s.synth_drive,
            attack: s.synth_attack,
            decay: s.synth_decay,
            release: s.synth_release,
        }
    }

    /// Writes the values back into the panel state (layer A).
    pub fn store(&self, s: &mut Stage4PanelState) {
        s.synth_osc_mode = self.osc_mode;
        s.synth_detune = self.detune;
        s.synth_filter_model = self.filter_model;
        s.synth_cutoff = self.cutoff;
        s.synth_resonance = self.resonance;
        s.synth_drive = self.drive;
        s.synth_attack = self.attack;
        s.synth_decay = self.decay;
        s.synth_release = self.release;
    }
}

impl Default for SynthView {
    /// The defaults of an untouched panel, which equal the engine's (`Stage4PanelState::default`).
    fn default() -> Self {
        Self::from_state(&Stage4PanelState::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_view_round_trips_through_the_panel_state() {
        let mut s = Stage4PanelState::default();
        let mut v = SynthView::from_state(&s);
        assert_eq!(v, SynthView::default());
        v.cutoff = 1234.0;
        v.attack = 0.7;
        v.osc_mode = SynthOscMode::Sample;
        v.store(&mut s);
        assert_eq!(s.synth_cutoff, 1234.0);
        assert_eq!(SynthView::from_state(&s), v);
    }
}
