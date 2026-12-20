//! Values the Modern UI Synth bay shows for the focused layer (manual p.27).
//!
//! `Stage4PanelState` keeps one set of `synth_*` knob fields and `ModernUiState` one set of tab
//! fields ([`SynthTabs`]): together they describe layer A and follow program loads. Layers B and C
//! keep their own copy in `ModernUiState::synth_view`, so a knob moved while B has the focus
//! changes B (the edits carry `SynthTarget::Layer`) and shows B's value afterwards. A program load
//! fills all three (`program_mirror.rs`).

use super::state::ModernUiState;
use super::synth_tabs::SynthTabs;
use crate::panel::Stage4PanelState;
use nord_core::cbin::SynthLayerDecoded;
use nord_core::synth::{FilterModel, SynthOscMode};

/// Knob, chip and tab values of one Synth layer shown by the bay.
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
    pub tabs: SynthTabs,
}

impl SynthView {
    /// Layer A: the panel state's `synth_*` fields and the Modern UI state's tab fields.
    pub fn from_state(s: &Stage4PanelState, m: &ModernUiState) -> Self {
        Self::with_tabs(s, SynthTabs::from_modern(m))
    }

    /// The panel state's knobs with the given tab values.
    fn with_tabs(s: &Stage4PanelState, tabs: SynthTabs) -> Self {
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
            tabs,
        }
    }

    /// Writes the values back (layer A).
    pub fn store(&self, s: &mut Stage4PanelState, m: &mut ModernUiState) {
        s.synth_osc_mode = self.osc_mode;
        s.synth_detune = self.detune;
        s.synth_filter_model = self.filter_model;
        s.synth_cutoff = self.cutoff;
        s.synth_resonance = self.resonance;
        s.synth_drive = self.drive;
        s.synth_attack = self.attack;
        s.synth_decay = self.decay;
        s.synth_release = self.release;
        self.tabs.store(m);
    }

    /// Layer B or C from a loaded program. The knob ranges are the ones `apply_program` uses for
    /// layer A; the Detune knob has no stored value and keeps `detune`.
    pub fn from_decoded(l: &SynthLayerDecoded, detune: f32) -> Self {
        Self {
            osc_mode: l.osc_mode,
            detune,
            filter_model: l.filter_model,
            cutoff: l.filter_cutoff_hz.clamp(40.0, 15000.0),
            resonance: l.filter_resonance.clamp(0.0, 1.0),
            drive: l.filter_drive.clamp(0.0, 1.0),
            attack: (l.env_attack_ms / 1000.0).clamp(0.001, 2.0),
            decay: (l.env_decay_ms / 1000.0).clamp(0.01, 4.0),
            release: (l.env_release_ms / 1000.0).clamp(0.01, 4.0),
            tabs: SynthTabs::from_decoded(l),
        }
    }
}

impl Default for SynthView {
    /// The defaults of an untouched panel, which equal the engine's. `ModernUiState::new` builds
    /// its layer B / C views from this, so it must not read a `ModernUiState`.
    fn default() -> Self {
        Self::with_tabs(&Stage4PanelState::default(), SynthTabs::default())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_view_round_trips_through_the_panel_and_modern_state() {
        let mut s = Stage4PanelState::default();
        let mut m = ModernUiState::new(false);
        let mut v = SynthView::from_state(&s, &m);
        assert_eq!(v, SynthView::default());
        v.cutoff = 1234.0;
        v.attack = 0.7;
        v.osc_mode = SynthOscMode::Sample;
        v.tabs.lfo_rate = 0.8;
        v.store(&mut s, &mut m);
        assert_eq!(s.synth_cutoff, 1234.0);
        assert_eq!(m.lfo_rate, 0.8);
        assert_eq!(SynthView::from_state(&s, &m), v);
    }

    #[test]
    fn a_decoded_layer_fills_knobs_and_tabs() {
        let l = SynthLayerDecoded {
            filter_cutoff_hz: 99_999.0,
            env_attack_ms: 500.0,
            lfo_amount: 0.6,
            ..Default::default()
        };
        let v = SynthView::from_decoded(&l, 0.35);
        assert_eq!(v.cutoff, 15000.0);
        assert!((v.attack - 0.5).abs() < 1e-6);
        assert_eq!(v.detune, 0.35);
        assert!((v.tabs.lfo_amt - 0.6).abs() < 1e-6);
    }
}
