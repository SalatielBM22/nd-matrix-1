//! Refreshes the values the Modern UI keeps itself when a program loads.
//!
//! `Stage4PanelState::apply_program` fills the panel fields, but the Synth LFO / Mod Env / Arp tab
//! values, the Master Clock pill, the FX chips and every layer-B / layer-C control live in
//! [`ModernUiState`] (no panel field backs them), so they kept the previous program's values.
//! `apply_program` stores the program and bumps `program_seq`; [`ModernUiState::sync_program`]
//! copies the stored values once per load. A Preset Library load leaves `pending_preset`, from which
//! the same call refreshes Organ B, Piano B and Synth B / C.
//!
//! Layer A of each section stays in the panel state (and, for the Synth tabs, the flat fields of
//! [`ModernUiState`]); layers B and C are mirrored here: Synth B and C (`synth_view[0..2]`),
//! Organ B (`organ_view_b`) and Piano B (`piano_view_b`). The FX chips mirror the chain
//! `apply_program` mirrors (the primary section's layer A chain). The 16 arpeggiator step chips
//! are not mirrored: they send no step, only `PatternOn`.

use super::layer_views::{OrganView, PianoView};
use super::state::ModernUiState;
use super::synth_tabs::SynthTabs;
use super::synth_view::SynthView;
use crate::panel::Stage4PanelState;
use nord_core::cbin::{FxDecoded, ProgramDecoded, SectionPreset};
use nord_core::morph::LayerId;
use nord_core::synth::SynthOscMode;

impl ModernUiState {
    /// Mirrors the program stored by `Stage4PanelState::apply_program` once per load, then the
    /// Synth B / C sample picks (`synth_sample_picks`).
    ///
    /// Also points the panel's shared Piano type, timbre and touch at layer A: `apply_program`
    /// shows the focused layer there, but the Modern UI keeps layer A in the panel state and layer
    /// B in `piano_view_b`.
    pub fn sync_program(&mut self, state: &mut Stage4PanelState) {
        self.mirror_program_load(state);
        if let Some((preset, single)) = state.pending_preset.take() {
            self.keep_views();
            self.mirror_preset(&preset, single);
        }
        // Last: a sample picked since the load switched its layer to Sample mode.
        for (view, picked) in self
            .synth_view
            .iter_mut()
            .zip(&mut state.synth_sample_picks)
        {
            if std::mem::take(picked) {
                view.osc_mode = SynthOscMode::Sample;
            }
        }
    }

    /// Copies the layer B / C controls of a loaded section preset (a single-layer load takes layer
    /// A of the file into the chosen layer). Layer A is not mirrored here: its controls follow only as far
    /// as `apply_section_preset` sets the panel fields.
    fn mirror_preset(&mut self, preset: &SectionPreset, single: Option<LayerId>) {
        match preset {
            SectionPreset::Organ(o) => self.organ_view_b = OrganView::from_decoded_b(o),
            SectionPreset::Piano(p) => match single {
                Some(LayerId::PianoB) => self.piano_view_b = PianoView::from_decoded(&p.layer_a),
                Some(_) => {}
                None => self.piano_view_b = PianoView::from_decoded(&p.layer_b),
            },
            SectionPreset::Synth(s) => {
                let layers = match single {
                    Some(LayerId::SynthB) => vec![(0, &s.layer_a)],
                    Some(LayerId::SynthC) => vec![(1, &s.layer_a)],
                    Some(_) => Vec::new(),
                    None => vec![(0, &s.layer_b), (1, &s.layer_c)],
                };
                for (i, l) in layers {
                    let detune = self.synth_view[i].detune;
                    self.synth_view[i] = SynthView::from_decoded(l, detune);
                }
            }
        }
    }

    fn mirror_program_load(&mut self, state: &mut Stage4PanelState) {
        if self.seen_program_seq == state.program_seq {
            return;
        }
        self.seen_program_seq = state.program_seq;
        if let Some(prog) = state.loaded_program.clone() {
            let a = PianoView::from_decoded(&prog.piano.layer_a);
            state.piano_cat = a.category;
            state.piano_timbre = a.timbre;
            state.piano_touch = a.touch;
            self.mirror_program(&prog, state.fx_focus, state.sync_knobs_on_program_load);
        }
    }

    /// Copies the Master Clock, the Synth tabs of all three layers, the Organ B, Piano B and
    /// Synth B / C controls, and the FX chip values of `prog` (`fx_focus` as in `apply_program`:
    /// `2` Synth, `1` Piano, else Organ). `sync_knobs` follows `apply_program`: when off, the
    /// Synth B / C knobs keep their positions (the tabs and chips always follow).
    pub fn mirror_program(&mut self, prog: &ProgramDecoded, fx_focus: usize, sync_knobs: bool) {
        self.bpm = prog.global.tempo_bpm.clamp(30.0, 300.0);
        SynthTabs::from_decoded(&prog.synth.layer_a).store(self);
        for (i, l) in [&prog.synth.layer_b, &prog.synth.layer_c]
            .into_iter()
            .enumerate()
        {
            let old = self.synth_view[i];
            let mut v = SynthView::from_decoded(l, old.detune);
            if !sync_knobs {
                // The knobs stay put; the mode and filter model follow, as for layer A.
                v = SynthView {
                    osc_mode: v.osc_mode,
                    filter_model: v.filter_model,
                    tabs: v.tabs,
                    ..old
                };
            }
            self.synth_view[i] = v;
        }
        self.organ_view_b = OrganView::from_decoded_b(&prog.organ);
        self.piano_view_b = PianoView::from_decoded(&prog.piano.layer_b);
        let fx = match fx_focus {
            2 => &prog.synth.fx_a,
            1 => &prog.piano.fx_a,
            _ => &prog.organ.fx,
        };
        self.mirror_fx_chips(fx);
    }

    fn mirror_fx_chips(&mut self, fx: &FxDecoded) {
        self.fx_dly_pp = fx.delay_ping_pong_on();
        self.fx_dly_ana = fx.delay_analog_on();
        self.fx_comp_fast = fx.comp_fast;
        self.fx_rev_bright = fx.reverb_color == 2;
        self.fx_rev_var = fx.reverb_variation();
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn piano_and_whole_synth_presets_reach_the_right_layers() {
        use nord_core::cbin::{PianoPresetDecoded, SynthPresetDecoded};
        use nord_core::piano::PianoCategory;
        use nord_core::synth::SynthOscMode;

        let mut state = Stage4PanelState::default();
        let mut modern = ModernUiState::new(true);
        let mut p = PianoPresetDecoded::default();
        p.layer_a.category = PianoCategory::Clav;
        p.layer_b.category = PianoCategory::Upright;
        let piano = SectionPreset::Piano(Box::new(p));
        state.apply_section_preset(&piano, None);
        modern.sync_program(&mut state);
        assert_eq!(modern.piano_view_b.category, PianoCategory::Upright);
        state.apply_section_preset(&piano, Some(LayerId::PianoB));
        modern.sync_program(&mut state);
        assert_eq!(modern.piano_view_b.category, PianoCategory::Clav);

        let mut d = SynthPresetDecoded::default();
        d.layer_b.osc_mode = SynthOscMode::Fm;
        d.layer_c.osc_mode = SynthOscMode::Sample;
        state.apply_section_preset(&SectionPreset::Synth(Box::new(d)), None);
        modern.sync_program(&mut state);
        assert_eq!(modern.synth_view[0].osc_mode, SynthOscMode::Fm);
        assert_eq!(modern.synth_view[1].osc_mode, SynthOscMode::Sample);
    }

    #[test]
    fn layer_b_and_c_modes_follow_a_program_when_the_knobs_stay() {
        use nord_core::synth::SynthOscMode;

        let mut modern = ModernUiState::new(true);
        let mut prog = ProgramDecoded::default();
        prog.synth.layer_b.osc_mode = SynthOscMode::Sample;
        let cutoff = modern.synth_view[0].cutoff;
        prog.synth.layer_b.filter_cutoff_hz = 500.0;
        modern.mirror_program(&prog, 0, false);
        assert_eq!(modern.synth_view[0].osc_mode, SynthOscMode::Sample);
        assert_eq!(modern.synth_view[0].cutoff, cutoff, "the knob stays");
    }

    #[test]
    fn a_section_preset_refreshes_the_b_and_c_views() {
        use nord_core::cbin::{OrganPresetDecoded, SynthPresetDecoded};
        use nord_core::organ::OrganModel;
        use nord_core::synth::SynthOscMode;

        let mut state = Stage4PanelState::default();
        let mut modern = ModernUiState::new(true);
        let mut o = OrganPresetDecoded::default();
        o.model_b = OrganModel::Vox;
        state.apply_section_preset(&SectionPreset::Organ(Box::new(o)), None);
        modern.sync_program(&mut state);
        assert_eq!(modern.organ_view_b.model, OrganModel::Vox);

        let mut d = SynthPresetDecoded::default();
        d.layer_a.osc_mode = SynthOscMode::Sample;
        let preset = SectionPreset::Synth(Box::new(d));
        state.apply_section_preset(&preset, Some(LayerId::SynthC));
        modern.sync_program(&mut state);
        assert_eq!(modern.synth_view[1].osc_mode, SynthOscMode::Sample);
        assert_eq!(
            modern.synth_view[0].osc_mode,
            SynthOscMode::Analog,
            "B untouched"
        );
    }

    use super::*;
    use nord_core::synth_types::{LfoDestination, LfoShape};

    fn program() -> ProgramDecoded {
        let mut p = ProgramDecoded::default();
        p.global.tempo_bpm = 93.0;
        let l = &mut p.synth.layer_a;
        l.lfo_shape = LfoShape::SampleAndHold;
        l.lfo_dest = LfoDestination::OscPitch;
        l.lfo_rate_hz = 10.05;
        l.lfo_amount = 0.6;
        l.lfo_mst_clk = true;
        l.osc_env_amount = -0.4;
        l.osc_env_attack_ms = 250.0;
        l.osc_env_decay_ms = 2500.0;
        l.osc_env_to_pitch = true;
        l.arp_enabled = true;
        l.arp.kb_sync = true;
        l.arp.mst_clk = false;
        l.arp.range = 127;
        l.vibrato_mode = 4;
        l.voice_priority = 2;
        let fx = &mut p.synth.fx_a;
        fx.delay_mode = 0b11;
        fx.comp_fast = true;
        fx.reverb_color = 2;
        fx.amp_type_new = 1 << 8;
        p
    }

    #[test]
    fn a_program_load_refreshes_the_tabs_and_chips() {
        let mut m = ModernUiState::new(false);
        m.mirror_program(&program(), 2, true);
        assert_eq!(m.bpm, 93.0);
        assert_eq!((m.lfo_shape_idx, m.lfo_dest_idx), (3, 1));
        assert!((m.lfo_rate - 0.5).abs() < 1e-3, "{}", m.lfo_rate);
        assert!((m.lfo_amt - 0.6).abs() < 1e-6);
        assert!(m.lfo_sync && m.mod_to_pitch && m.arp_run && m.arp_kb_sync && !m.arp_mst_clk);
        assert!((m.osc_env_amt + 0.4).abs() < 1e-6);
        assert!(
            (m.mod_atk - 0.25).abs() < 1e-6 && m.mod_dec == 1.0,
            "decay clamps to 1"
        );
        assert_eq!(m.arp_range_oct, 4);
        assert_eq!((m.synth_vibrato_idx, m.synth_priority_idx), (2, 2));
        assert!(m.fx_dly_pp && m.fx_dly_ana && m.fx_comp_fast && m.fx_rev_bright);
        assert!(m.fx_rev_var, "amp_type_new bit 8 = reverb variation");
    }

    #[test]
    fn the_fx_chips_follow_the_focused_section() {
        let mut p = ProgramDecoded::default();
        p.piano.fx_a.comp_fast = true;
        let mut m = ModernUiState::new(false);
        m.mirror_program(&p, 1, true);
        assert!(m.fx_comp_fast);
        m.mirror_program(&p, 0, true);
        assert!(!m.fx_comp_fast, "organ chain has it off");
    }

    #[test]
    fn layers_b_and_c_and_the_other_sections_follow_a_load() {
        let mut p = program();
        p.synth.layer_b.lfo_amount = 0.7;
        p.synth.layer_b.filter_cutoff_hz = 1234.0;
        p.synth.layer_c.arp_enabled = true;
        p.organ.model_b = nord_core::organ::OrganModel::Vox;
        p.piano.layer_b.category = nord_core::piano::PianoCategory::Clav;
        let mut m = ModernUiState::new(false);
        m.synth_view[0].detune = 0.9;
        m.mirror_program(&p, 2, true);
        assert!((m.synth_view[0].tabs.lfo_amt - 0.7).abs() < 1e-6);
        assert_eq!(m.synth_view[0].cutoff, 1234.0);
        assert_eq!(
            m.synth_view[0].detune, 0.9,
            "detune is not stored in a program"
        );
        assert!(m.synth_view[1].tabs.arp_run);
        assert!(
            !m.synth_view[0].tabs.arp_run,
            "layer B has its own run flag"
        );
        assert!(m.arp_run, "layer A's flat fields");
        assert_eq!(m.organ_view_b.model, nord_core::organ::OrganModel::Vox);
        assert_eq!(
            m.piano_view_b.category,
            nord_core::piano::PianoCategory::Clav
        );
    }

    #[test]
    fn knobs_of_layers_b_and_c_stay_when_knob_sync_is_off() {
        let mut p = program();
        p.synth.layer_b.filter_cutoff_hz = 1234.0;
        p.synth.layer_b.lfo_amount = 0.7;
        let mut m = ModernUiState::new(false);
        let before = m.synth_view[0].cutoff;
        m.mirror_program(&p, 2, false);
        assert_eq!(m.synth_view[0].cutoff, before);
        assert!((m.synth_view[0].tabs.lfo_amt - 0.7).abs() < 1e-6);
    }

    #[test]
    fn a_load_points_the_shared_piano_buttons_at_layer_a() {
        let mut p = program();
        p.piano.layer_a.category = nord_core::piano::PianoCategory::Upright;
        p.piano.layer_b.category = nord_core::piano::PianoCategory::Clav;
        let mut s = Stage4PanelState::default();
        s.apply_program(&p);
        s.piano_cat = nord_core::piano::PianoCategory::Clav; // as if B had the focus at load
        let mut m = ModernUiState::new(false);
        m.sync_program(&mut s);
        assert_eq!(s.piano_cat, nord_core::piano::PianoCategory::Upright);
    }

    #[test]
    fn sync_program_runs_once_per_load() {
        let mut s = Stage4PanelState::default();
        let mut m = ModernUiState::new(false);
        m.sync_program(&mut s);
        assert_eq!(m.bpm, 120.0, "no program loaded yet");
        s.apply_program(&program());
        m.sync_program(&mut s);
        assert_eq!(m.bpm, 93.0);
        m.bpm = 140.0;
        m.sync_program(&mut s);
        assert_eq!(m.bpm, 140.0, "same load is not mirrored twice");
        s.apply_program(&program());
        m.sync_program(&mut s);
        assert_eq!(m.bpm, 93.0, "a new load is");
    }
}
