//! Refreshes the values the Modern UI keeps itself when a program loads.
//!
//! `Stage4PanelState::apply_program` fills the panel fields, but the Synth LFO / Mod Env / Arp tab
//! values, the Master Clock pill and the FX chips live in [`ModernUiState`] (no panel field backs
//! them), so they kept the previous program's values. `apply_program` stores the program and bumps
//! `program_seq`; [`ModernUiState::sync_program`] copies the stored values once per load.
//!
//! ASSUMED: the Synth tab shows one set of values, so it mirrors the layer that has the Synth
//! focus at load time (the Modern UI sends edits to that layer); a later focus change does not
//! re-read the program (the per-layer copies are owned by the Synth bay work, `synth_view.rs`).
//! The FX chips mirror the chain `apply_program` mirrors (the primary section's layer A chain).
//! The 16 arpeggiator step chips are not mirrored: they send no step, only `PatternOn`.

use super::state::ModernUiState;
use super::zones::Section;
use crate::panel::Stage4PanelState;
use nord_core::cbin::{FxDecoded, ProgramDecoded, SynthLayerDecoded};
use nord_core::synth_types::{LfoDestination, LfoShape};

/// Index no chip or select option has: nothing is lit and the select shows "—".
const NONE_IDX: usize = usize::MAX;

/// LFO Rate knob range `0.1 .. 20 Hz` (`0.1 + knob * 19.9`, sent by the LFO Rate knob).
const LFO_MIN_HZ: f32 = 0.1;
const LFO_SPAN_HZ: f32 = 19.9;

/// Chip index of an LFO shape (`Tri`, `Saw`, `Sqr`, `S&H`); the ramp-down shape has no chip.
fn lfo_shape_idx(shape: LfoShape) -> usize {
    match shape {
        LfoShape::Triangle => 0,
        LfoShape::Saw => 1,
        LfoShape::Square => 2,
        LfoShape::SampleAndHold => 3,
        LfoShape::SawDown => NONE_IDX,
    }
}

/// Chip index of an LFO destination (`Flt`, `Osc`, `Ctrl`); LFO off has no chip.
fn lfo_dest_idx(dest: LfoDestination) -> usize {
    match dest {
        LfoDestination::FilterCutoff => 0,
        LfoDestination::OscPitch => 1,
        LfoDestination::OscCtrl => 2,
        LfoDestination::Off => NONE_IDX,
    }
}

/// Vibrato select index (`Off`, `Wheel`, `AT`, `Delay`) of the stored source `0` none, `1` ON,
/// `2` DLY, `3` WHL, `4` A.T., `5` PED; ON and PED are not offered by the select.
fn vibrato_idx(stored: u8) -> usize {
    match stored {
        0 => 0,
        3 => 1,
        4 => 2,
        2 => 3,
        _ => NONE_IDX,
    }
}

impl ModernUiState {
    /// Mirrors the program stored by `Stage4PanelState::apply_program` once per load.
    pub fn sync_program(&mut self, state: &Stage4PanelState) {
        if self.seen_program_seq == state.program_seq {
            return;
        }
        self.seen_program_seq = state.program_seq;
        if let Some(prog) = state.loaded_program.as_deref() {
            self.mirror_program(prog, state.fx_focus);
        }
    }

    /// Copies the Master Clock, Synth tab and FX chip values of `prog` (`fx_focus` as in
    /// `apply_program`: `2` Synth, `1` Piano, else Organ).
    pub fn mirror_program(&mut self, prog: &ProgramDecoded, fx_focus: usize) {
        self.bpm = prog.global.tempo_bpm.clamp(30.0, 300.0);
        let layer = match self.kb.focus(Section::Synth) {
            1 => &prog.synth.layer_b,
            2 => &prog.synth.layer_c,
            _ => &prog.synth.layer_a,
        };
        self.mirror_synth_tabs(layer);
        let fx = match fx_focus {
            2 => &prog.synth.fx_a,
            1 => &prog.piano.fx_a,
            _ => &prog.organ.fx,
        };
        self.mirror_fx_chips(fx);
    }

    fn mirror_synth_tabs(&mut self, l: &SynthLayerDecoded) {
        self.lfo_shape_idx = lfo_shape_idx(l.lfo_shape);
        self.lfo_dest_idx = lfo_dest_idx(l.lfo_dest);
        self.lfo_rate = ((l.lfo_rate_hz - LFO_MIN_HZ) / LFO_SPAN_HZ).clamp(0.0, 1.0);
        self.lfo_amt = l.lfo_amount.clamp(0.0, 1.0);
        self.lfo_sync = l.lfo_mst_clk;
        self.osc_env_amt = l.osc_env_amount.clamp(-1.0, 1.0);
        self.mod_atk = (l.osc_env_attack_ms / 1000.0).clamp(0.0, 1.0);
        self.mod_dec = (l.osc_env_decay_ms / 1000.0).clamp(0.0, 1.0);
        self.mod_to_pitch = l.osc_env_to_pitch;
        self.arp_run = l.arp_enabled;
        self.arp_kb_sync = l.arp.kb_sync;
        self.arp_mst_clk = l.arp.mst_clk;
        self.arp_range_oct = (1 + l.arp.range_thirds() / 3).clamp(1, 4);
        self.synth_vibrato_idx = vibrato_idx(l.vibrato_mode);
        self.synth_priority_idx = usize::from(l.voice_priority.min(2));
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
    use super::*;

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
        m.mirror_program(&program(), 2);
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
    fn values_without_a_chip_light_nothing() {
        let mut p = ProgramDecoded::default();
        p.synth.layer_a.lfo_shape = LfoShape::SawDown;
        p.synth.layer_a.lfo_dest = LfoDestination::Off;
        p.synth.layer_a.vibrato_mode = 5;
        let mut m = ModernUiState::new(false);
        m.mirror_program(&p, 2);
        assert_eq!(
            (m.lfo_shape_idx, m.lfo_dest_idx, m.synth_vibrato_idx),
            (NONE_IDX, NONE_IDX, NONE_IDX)
        );
    }

    #[test]
    fn the_fx_chips_follow_the_focused_section() {
        let mut p = ProgramDecoded::default();
        p.piano.fx_a.comp_fast = true;
        let mut m = ModernUiState::new(false);
        m.mirror_program(&p, 1);
        assert!(m.fx_comp_fast);
        m.mirror_program(&p, 0);
        assert!(!m.fx_comp_fast, "organ chain has it off");
    }

    #[test]
    fn sync_program_runs_once_per_load() {
        let mut s = Stage4PanelState::default();
        let mut m = ModernUiState::new(false);
        m.sync_program(&s);
        assert_eq!(m.bpm, 120.0, "no program loaded yet");
        s.apply_program(&program());
        m.sync_program(&s);
        assert_eq!(m.bpm, 93.0);
        m.bpm = 140.0;
        m.sync_program(&s);
        assert_eq!(m.bpm, 140.0, "same load is not mirrored twice");
        s.apply_program(&program());
        m.sync_program(&s);
        assert_eq!(m.bpm, 93.0, "a new load is");
    }
}
