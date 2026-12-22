//! `SynthLayer::osc_ctrl_fixed`: WAVE and PURE pulse sounds ignore Osc Ctrl (OQ67).

use super::*;

fn render(set: impl Fn(&mut SynthLayer)) -> Vec<f32> {
    let mut s = SynthLayer::new(48_000.0);
    set(&mut s);
    s.note_on(48, 100);
    (0..4_800).map(|_| s.render_frame()[0]).collect()
}

fn pulse(ctrl_width: f32, fixed: bool) -> Vec<f32> {
    render(|s| {
        s.waveform = VaWaveform::Pulse;
        s.pure_pulse_width = Some([0.33, ctrl_width]);
        s.pulse_width = ctrl_width;
        s.osc_ctrl_fixed = fixed;
    })
}

fn wave(position: f32, fixed: bool) -> Vec<f32> {
    render(|s| {
        s.osc_mode = SynthOscMode::Wavetable;
        s.wavetable_index = 3;
        s.wavetable_position = position;
        s.osc_ctrl_fixed = fixed;
    })
}

#[test]
fn a_pure_pulse_keeps_its_width_when_fixed() {
    assert_eq!(pulse(0.06, true), pulse(0.33, true));
    assert_ne!(pulse(0.06, false), pulse(0.33, false));
}

#[test]
fn a_wave_sound_ignores_the_position_when_fixed() {
    assert_eq!(wave(0.8, true), wave(0.0, false));
    assert_ne!(wave(0.8, false), wave(0.0, false));
}

#[test]
fn the_osc_ctrl_lfo_is_inert_on_a_fixed_pulse() {
    let lfo = |fixed| {
        render(|s| {
            s.waveform = VaWaveform::Pulse;
            s.pure_pulse_width = Some([0.5, 0.5]);
            s.lfo_dest = LfoDestination::OscCtrl;
            s.lfo_amount = 1.0;
            s.lfo_rate_hz = 20.0;
            s.osc_ctrl_fixed = fixed;
        })
    };
    let still = render(|s| {
        s.waveform = VaWaveform::Pulse;
        s.lfo_dest = LfoDestination::OscCtrl;
    });
    assert_eq!(lfo(true), still);
    assert_ne!(lfo(false), still);
}

#[test]
fn a_new_layer_is_not_fixed() {
    assert!(!SynthLayer::new(48_000.0).osc_ctrl_fixed);
}

#[test]
fn a_program_load_marks_only_pure_pulse_waves() {
    let load = |category, wave, waveform| {
        let mut dec = crate::cbin::SynthLayerDecoded {
            osc_mode: SynthOscMode::Analog,
            osc_category: category,
            osc_wave: wave,
            waveform,
            ..Default::default()
        };
        dec.detune = 7.0;
        let mut s = SynthLayer::new(48_000.0);
        let mut morph = crate::morph::MorphParameter::new(0.0);
        crate::synth_params::apply_decoded_layer(&mut s, &mut morph, &dec);
        // The table duty only; the second entry is whatever the load mapped.
        s.pure_pulse_width.map(|[table, _]| table)
    };
    assert_eq!(load(0, 4, VaWaveform::Pulse), Some(0.33));
    assert_eq!(load(0, 5, VaWaveform::Pulse), Some(0.10));
    assert_eq!(load(0, 3, VaWaveform::Pulse), Some(0.5));
    assert_eq!(load(0, 2, VaWaveform::Saw), None);
}

#[test]
fn a_panel_width_edit_still_wins_on_a_fixed_pulse() {
    let edited = |fixed| {
        render(|s| {
            s.waveform = VaWaveform::Pulse;
            s.pure_pulse_width = Some([0.33, 0.33]);
            s.pulse_width = 0.2;
            s.osc_ctrl_fixed = fixed;
        })
    };
    assert_eq!(edited(true), edited(false));
}
