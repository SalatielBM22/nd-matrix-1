//! Presets of the firmware bar: the whole-engine sets and the per-engine Classic / Firmware
//! buttons. A per-engine preset copies only that engine's fields from the whole-engine preset,
//! so the other engines keep what the user picked.

use nord_core::render_opts::FirmwareOptions;

/// Engine group with its own Classic / Firmware preset buttons.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Engine {
    /// Tone source, B3 / Farfisa stages, rotary, Leslie, level.
    Organ,
    /// Level law, bus scale, layer law.
    Piano,
    /// Chain, stages, P table, filter, measured laws, shape, sample kernel / pitch, layer law.
    Synth,
    /// Amp path and every firmware FX port.
    Fx,
}

/// Pre-firmware engine: `--legacy-all` plus the engine amp path.
pub fn classic() -> FirmwareOptions {
    FirmwareOptions {
        amp_path: Some(false),
        ..FirmwareOptions::legacy_all()
    }
}

/// Every verified firmware path (`--firmware-all`).
pub fn firmware() -> FirmwareOptions {
    FirmwareOptions::firmware_all()
}

/// Copies the fields of `engine` from `src` into `dst`.
pub fn copy_engine(dst: &mut FirmwareOptions, src: &FirmwareOptions, engine: Engine) {
    match engine {
        Engine::Organ => {
            dst.tone_source = src.tone_source;
            dst.legacy_vox = src.legacy_vox;
            dst.legacy_b3 = src.legacy_b3;
            dst.b3_tail = src.b3_tail;
            dst.organ_key_click = src.organ_key_click;
            dst.farfisa_processor = src.farfisa_processor;
            dst.b3_bass_processor = src.b3_bass_processor;
            dst.b3_bass_exact = src.b3_bass_exact;
            dst.b3_processor = src.b3_processor;
            dst.b3_percussion_gain = src.b3_percussion_gain;
            dst.b3_percussion_envelope = src.b3_percussion_envelope;
            dst.rotary_drive = src.rotary_drive;
            dst.organ_level = src.organ_level;
            dst.leslie_firmware = src.leslie_firmware;
            dst.leslie_gain_mdb = src.leslie_gain_mdb;
            dst.leslie_ring = src.leslie_ring;
            dst.measured_tick = src.measured_tick;
        }
        Engine::Piano => {
            dst.piano_firmware_level = src.piano_firmware_level;
            dst.piano_bus_scale = src.piano_bus_scale;
            dst.piano_touch = src.piano_touch;
            dst.piano_pedal_voices = src.piano_pedal_voices;
            dst.piano_soft_pedal = src.piano_soft_pedal;
            dst.pedal_cc64 = src.pedal_cc64;
            dst.piano_pedal_restrike = src.piano_pedal_restrike;
            dst.piano_slew = src.piano_slew;
            dst.piano_chain_scale = src.piano_chain_scale;
            dst.piano_smp_ring = src.piano_smp_ring;
            dst.piano_layer_law = src.piano_layer_law;
        }
        Engine::Synth => {
            dst.synth_chain = src.synth_chain;
            dst.synth_stages = src.synth_stages;
            dst.synth_knob_laws = src.synth_knob_laws;
            dst.synth_velocity_fw = src.synth_velocity_fw;
            dst.synth_fw_resonance = src.synth_fw_resonance;
            dst.synth_res_smooth = src.synth_res_smooth;
            dst.synth_ladder_law = src.synth_ladder_law;
            dst.synth_ladder_rate = src.synth_ladder_rate;
            dst.synth_osc_pre_filter = src.synth_osc_pre_filter;
            dst.synth_fw_lfo_law = src.synth_fw_lfo_law;
            dst.synth_osc_env_morph = src.synth_osc_env_morph;
            dst.synth_p = src.synth_p;
            dst.filter_engine = src.filter_engine;
            dst.measured_laws = src.measured_laws;
            dst.synth_shape_milli = src.synth_shape_milli;
            dst.sample_kernel_key = src.sample_kernel_key;
            dst.sample_pitch_fw = src.sample_pitch_fw;
            dst.synth_layer_law = src.synth_layer_law;
            dst.measured_tick = src.measured_tick;
            dst.synth_sustain_pedal = src.synth_sustain_pedal;
            dst.firmware_morph = src.firmware_morph;
            dst.arp_firmware = src.arp_firmware;
            dst.arp_firmware_gate = src.arp_firmware_gate;
        }
        Engine::Fx => {
            dst.fx = src.fx;
            dst.amp_path = src.amp_path;
            dst.fx_rate_match = src.fx_rate_match;
        }
    }
}

/// Applies the Classic (`firmware == false`) or Firmware preset to one engine.
pub fn apply_engine(o: &mut FirmwareOptions, engine: Engine, firmware_set: bool) {
    let src = if firmware_set { firmware() } else { classic() };
    copy_engine(o, &src, engine);
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENGINES: [Engine; 4] = [Engine::Organ, Engine::Piano, Engine::Synth, Engine::Fx];

    #[test]
    fn the_organ_copy_carries_the_percussion_switches() {
        let mut src = classic();
        src.b3_percussion_gain = Some(true);
        src.b3_percussion_envelope = Some(true);
        let mut dst = classic();
        copy_engine(&mut dst, &src, Engine::Organ);
        assert_eq!(dst.b3_percussion_gain, Some(true));
        assert_eq!(dst.b3_percussion_envelope, Some(true));
    }

    #[test]
    fn engine_presets_compose_to_the_whole_presets() {
        for (fw, whole) in [(true, firmware()), (false, classic())] {
            let mut o = if fw { classic() } else { firmware() };
            // engine-wide settings: only the whole presets change them
            o.firmware_routing = whole.firmware_routing;
            o.program_transpose = whole.program_transpose;
            o.control_laws = whole.control_laws;
            for e in ENGINES {
                apply_engine(&mut o, e, fw);
            }
            assert_eq!(o, whole, "firmware={fw}");
        }
    }

    #[test]
    fn classic_restores_every_default_flip() {
        // D142 synth velocity, D165 piano Touch, D166 arpeggiator walk and morph law
        let c = classic();
        assert!(!c.synth_velocity_fw && !c.piano_touch);
        // D262: the pedal-down firmware voice list is a default flip too (issue #679).
        assert!(!c.piano_pedal_voices && firmware().piano_pedal_voices);
        // D281: the verified piano layer level law is a default flip too.
        assert!(!c.piano_layer_law && firmware().piano_layer_law);
        // D279: the CC64 law and the soft pedal law are default flips too.
        assert!(!c.pedal_cc64 && !c.piano_soft_pedal);
        assert!(firmware().pedal_cc64 && firmware().piano_soft_pedal);
        // D282: the pedal re-strike hold is a default flip too.
        assert!(!c.piano_pedal_restrike && firmware().piano_pedal_restrike);
        // D292: the Vox firmware source is a default flip too (`legacy_vox` is the opt-out).
        assert!(c.legacy_vox && !firmware().legacy_vox);
        // D225: the B3 generator is a default flip too (`legacy_b3` is the opt-out).
        assert!(c.legacy_b3 && !firmware().legacy_b3);
        assert!(!c.arp_firmware && !c.arp_firmware_gate && !c.firmware_morph);
        // D223: the firmware resonance position is a default flip too.
        assert!(!c.synth_fw_resonance && firmware().synth_fw_resonance);
        // D276: the Ladder24 cutoff law is a default flip too.
        assert!(!c.synth_ladder_law && firmware().synth_ladder_law);
        // D363: the exact Ladder24 pole and the oscillator constant ahead of the filter are default flips too.
        assert!(!c.synth_ladder_rate && firmware().synth_ladder_rate);
        assert!(!c.synth_osc_pre_filter && firmware().synth_osc_pre_filter);
        // D326: the firmware cutoff LFO law is a default flip too.
        assert!(!c.synth_fw_lfo_law && firmware().synth_fw_lfo_law);
        // D322: the firmware Env To Pitch law is a default flip too.
        assert!(!c.synth_osc_env_morph && firmware().synth_osc_env_morph);
        // D176: the rate-matched amp is on by default and in the Firmware preset, off in Classic.
        assert!(!c.fx_rate_match && firmware().fx_rate_match);
        assert!(FirmwareOptions::default().fx_rate_match);
        let f = firmware();
        assert!(f.synth_velocity_fw && f.piano_touch && f.arp_firmware && f.firmware_morph);
        let mut o = f;
        for e in ENGINES {
            apply_engine(&mut o, e, false);
        }
        assert!(!o.synth_velocity_fw && !o.piano_touch && !o.arp_firmware && !o.firmware_morph);
    }

    #[test]
    fn the_organ_preset_copies_the_key_click_switch() {
        let mut o = FirmwareOptions {
            organ_key_click: Some(false),
            ..classic()
        };
        apply_engine(&mut o, Engine::Organ, true);
        assert_eq!(
            o.organ_key_click, None,
            "the preset restores the click-on default"
        );
    }

    #[test]
    fn an_engine_preset_leaves_the_other_engines_alone() {
        let mut o = FirmwareOptions {
            leslie_firmware: true,
            piano_layer_law: true,
            sample_pitch_fw: true,
            ..classic()
        };
        apply_engine(&mut o, Engine::Fx, true);
        assert!(o.fx == FirmwareOptions::firmware_all().fx && o.amp_path.is_none());
        assert!(o.leslie_firmware && o.piano_layer_law && o.sample_pitch_fw);
        apply_engine(&mut o, Engine::Synth, false);
        assert!(!o.sample_pitch_fw && o.leslie_firmware, "synth reset only");
        apply_engine(&mut o, Engine::Organ, false);
        assert!(!o.leslie_firmware && o.piano_layer_law);
        apply_engine(&mut o, Engine::Piano, false);
        assert!(!o.piano_layer_law);
    }
}
