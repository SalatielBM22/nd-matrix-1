//! Flags and controller messages of `program_sweep` (D166): `--legacy-arp`, `--legacy-morph`,
//! `--arp-fw-gate`, `--legacy-fx-rate` (D180), `--legacy-lp24` (D325), `--legacy-clean-drive` (D1208), `--legacy-synth-resonance` (D223), `--no-synth-ladder-law` (D276), `--legacy-synth-ladder-rate` / `--legacy-synth-osc-pre-filter` (D363), `--legacy-mod-fx-laws` (D380), `--pump-clock-law` / `--chorus-ext40` (D365), `--fx-compressor-response` (D362), `--fx-delay-ping-pong` (D486), `--legacy-delay-fb-filter` (D1152), `--fx-mod1-rate-morph`, and the Mod Wheel / Control Pedal / aftertouch values sent before the notes.

use nord_core::midi::MidiEvent;
use nord_core::render::TimedEvent;
use nord_core::render_opts::FirmwareOptions;

/// Controller messages sent before the notes: Mod Wheel (CC 1), the Control Pedal (CC 11) and
/// channel aftertouch, each only when its value is given.
pub fn controller_events(
    wheel: Option<u8>,
    aftertouch: Option<u8>,
    pedal: Option<u8>,
) -> Vec<TimedEvent> {
    let cc = |controller, value: u8| TimedEvent {
        frame: 0,
        event: MidiEvent::ControlChange {
            channel: 0,
            controller,
            value: value.min(127),
        },
    };
    let mut v = Vec::new();
    v.extend(wheel.map(|x| cc(1, x)));
    v.extend(pedal.map(|x| cc(11, x)));
    v.extend(aftertouch.map(|x| TimedEvent {
        frame: 0,
        event: MidiEvent::ChannelAftertouch {
            channel: 0,
            pressure: x.min(127),
        },
    }));
    v
}

/// `--legacy-arp` / `--legacy-morph` restore the pre-D166 arpeggiator walk and morph law;
/// `--no-arp-gate` turns the 2/3 gate (default since D168) off; `--legacy-arp` turns it off too.
pub fn apply_legacy_flags(o: &mut FirmwareOptions, args: &[String]) {
    let has = |name: &str| args.iter().any(|a| a == name);
    if has("--synth-fm-unison") {
        o.synth_fm_unison = true;
    }
    if has("--synth-fixed-osc-ctrl") {
        o.synth_fixed_osc_ctrl = true;
    }
    if has("--synth-octave-limit") {
        o.synth_octave_limit = true;
    }
    if has("--synth-knob-words") {
        o.synth_knob_words = true;
    }
    if has("--synth-arp-range-law") {
        o.synth_arp_range_law = true;
    }
    if has("--synth-arp-accent-law") {
        o.synth_arp_accent_law = true;
    }
    if has("--synth-lfo-unipolar") {
        o.synth_lfo_unipolar = true;
    }
    if has("--synth-glide-law") {
        o.synth_glide_law = true;
    }
    if has("--synth-stage-unison") {
        o.synth_stage_unison = true;
    }
    if has("--arp-fw-gate") {
        o.arp_firmware_gate = true;
    }
    if has("--no-arp-gate") {
        o.arp_firmware_gate = false;
    }
    if has("--legacy-arp") {
        o.arp_firmware = false;
        o.arp_firmware_gate = false;
    }
    if has("--legacy-morph") {
        o.firmware_morph = false;
    }
    // D180: the rate match is the default in both modes; `--legacy-fx-rate` turns it off in both.
    if has("--legacy-fx-rate") {
        o.fx_rate_match = false;
    }
    // D223: the firmware resonance position is the default in both modes; the legacy flag turns
    // it off in both.
    if has("--legacy-synth-resonance") {
        o.synth_fw_resonance = false;
    }
    // D322: the firmware Env To Pitch law is the default in both modes; the opt-out turns it off.
    if has("--legacy-synth-osc-env-morph") {
        o.synth_osc_env_morph = false;
    }
    // D276: the Ladder24 cutoff law is the default in both modes; the opt-out turns it off in both.
    if has("--no-synth-ladder-law") || has("--legacy-synth-ladder-law") {
        o.synth_ladder_law = false;
    }
    // Opt-in Boxxx corrections (oracle-backed, not default): the oracle envelope law and the
    // oracle white-noise row, switched on in both modes so the sweep can measure what they move.
    if has("--synth-fw-adr-law") {
        o.synth_fw_adr_law = true;
    }
    if has("--synth-noise-row-oracle") {
        o.synth_noise_row_oracle = true;
    }
    // D363: the exact Ladder24 pole and the 0.25 oscillator constant ahead of the filter are the
    // default in both modes (opt-in D336 / D340); the opt-outs turn them off in both. The old opt-in
    // spellings stay accepted.
    if has("--synth-ladder-rate") {
        o.synth_ladder_rate = true;
    }
    if has("--synth-osc-pre-filter") {
        o.synth_osc_pre_filter = true;
    }
    if has("--legacy-synth-ladder-rate") {
        o.synth_ladder_rate = false;
    }
    if has("--legacy-synth-osc-pre-filter") {
        o.synth_osc_pre_filter = false;
    }
    // D326: the firmware cutoff LFO law is the default in both modes; the opt-out turns it off in both.
    if has("--legacy-synth-lfo-law") || has("--no-synth-fw-lfo-law") {
        o.synth_fw_lfo_law = false;
    }
    // D327: the resonance pass smoother is the default in both modes; the opt-out turns it off in both.
    if has("--legacy-synth-res-smooth") {
        o.synth_res_smooth = false;
    }
    // D173: the default FX ports were PARITY and the firmware mode (every port on) was left alone;
    // since D410 the default is ALL as well, so the opt-out applies to both modes.
    if has("--legacy-fx-ports") && o.fx == nord_core::fx::FirmwareFx::DEFAULT {
        o.fx = nord_core::fx::FirmwareFx::PRE_PARITY;
    }
    // D325: the firmware LP24 / HP24 pair is the default in both modes; the opt-out turns it off in
    // both. After `--legacy-fx-ports`, whose `o.fx == DEFAULT` test the opt-out would otherwise fail.
    if has("--legacy-clean-drive") {
        o.fx.clean_drive = false;
    }
    if has("--legacy-lp24") {
        o.fx.lp24 = false;
    }
    // D380: the verified Mod 1 / Mod 2 laws are the default in both modes; the opt-out turns them
    // off in both (after `--legacy-fx-ports`, which sets the whole port set). `--mod-fx-laws` stays
    // accepted. D365: the other two modulation FX paths stay opt-in, on in both modes.
    o.fx.mod_fx_laws |= has("--mod-fx-laws");
    if has("--legacy-mod-fx-laws") {
        o.fx.mod_fx_laws = false;
    }
    o.fx.pump_clock_law |= has("--pump-clock-law");
    o.fx.compressor_response |= has("--fx-compressor-response");
    // D1152: the delay feedback filter is the default in both modes; the opt-out turns it off in
    // both. The ping-pong matrix stays opt-in (D486), on in both modes.
    o.apply_delay_args(args);
    o.fx.delay_ping_pong |= has("--fx-delay-ping-pong");
    o.fx.mod1_rate_morph |= has("--fx-mod1-rate-morph");
    o.fx.chorus_ext40 |= has("--chorus-ext40");
    // D410: the firmware reverb routines and the `kRvbAmt` laws are the default in both modes; the
    // opt-out restores the engine FDN reverb in both.
    if has("--legacy-reverb") || has("--engine-reverb") {
        o.fx.reverb = false;
        o.fx.reverb_mix = false;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn args(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn legacy_flags_turn_the_arp_and_morph_defaults_off_in_both_modes() {
        let mut o = FirmwareOptions::default();
        apply_legacy_flags(&mut o, &args(&[]));
        assert!(o.arp_firmware && o.firmware_morph && o.arp_firmware_gate);
        apply_legacy_flags(&mut o, &args(&["--legacy-arp"]));
        assert!(!o.arp_firmware && o.firmware_morph);
        apply_legacy_flags(&mut o, &args(&["--legacy-morph"]));
        assert!(!o.firmware_morph);
    }

    #[test]
    fn legacy_reverb_turns_the_two_reverb_ports_off_in_both_modes() {
        let mut o = FirmwareOptions::default();
        apply_legacy_flags(&mut o, &args(&[]));
        assert!(o.fx.reverb && o.fx.reverb_mix, "on by default since D410");
        apply_legacy_flags(&mut o, &args(&["--legacy-reverb"]));
        assert!(!o.fx.reverb && !o.fx.reverb_mix && o.fx.delay_laws);
    }

    #[test]
    fn mod_fx_laws_are_the_default_in_both_modes_and_the_legacy_flag_turns_them_off() {
        for mut o in [FirmwareOptions::default(), FirmwareOptions::firmware_all()] {
            apply_legacy_flags(&mut o, &args(&[]));
            assert!(
                o.fx.mod_fx_laws
                    && !o.fx.pump_clock_law
                    && !o.fx.chorus_ext40
                    && !o.fx.delay_ping_pong
                    && !o.fx.compressor_response
            );
            apply_legacy_flags(&mut o, &args(&["--legacy-mod-fx-laws"]));
            assert!(!o.fx.mod_fx_laws);
            // the old opt-in spelling switches them back on; the other two paths stay opt-in (D365)
            apply_legacy_flags(
                &mut o,
                &args(&[
                    "--mod-fx-laws",
                    "--pump-clock-law",
                    "--chorus-ext40",
                    "--fx-compressor-response",
                    "--fx-delay-ping-pong",
                    "--fx-mod1-rate-morph",
                ]),
            );
            assert!(
                o.fx.mod_fx_laws
                    && o.fx.pump_clock_law
                    && o.fx.chorus_ext40
                    && o.fx.compressor_response
                    && o.fx.delay_fb_filter
                    && o.fx.mod1_rate_morph
                    && o.fx.delay_ping_pong
            );
        }
        // with `--legacy-fx-ports` (which resets the port set) the opt-out still lands
        let mut o = FirmwareOptions::default();
        apply_legacy_flags(
            &mut o,
            &args(&["--legacy-fx-ports", "--legacy-mod-fx-laws"]),
        );
        assert!(!o.fx.mod_fx_laws);
    }

    #[test]
    fn the_delay_filter_opt_out_turns_the_defaults_off_in_both_modes() {
        for mut o in [FirmwareOptions::default(), FirmwareOptions::firmware_all()] {
            apply_legacy_flags(&mut o, &args(&[]));
            assert!(o.fx.delay_fb_filter && !o.fx.delay_ping_pong);
            apply_legacy_flags(&mut o, &args(&["--legacy-delay-fb-filter"]));
            assert!(!o.fx.delay_fb_filter);
        }
    }

    #[test]
    fn legacy_kick_flags_turn_the_d363_defaults_off_in_both_modes() {
        for mut o in [FirmwareOptions::default(), FirmwareOptions::firmware_all()] {
            apply_legacy_flags(&mut o, &args(&[]));
            assert!(o.synth_ladder_rate && o.synth_osc_pre_filter);
            apply_legacy_flags(&mut o, &args(&["--legacy-synth-ladder-rate"]));
            assert!(!o.synth_ladder_rate && o.synth_osc_pre_filter);
            apply_legacy_flags(&mut o, &args(&["--legacy-synth-osc-pre-filter"]));
            assert!(!o.synth_osc_pre_filter);
            // the old opt-in spellings switch them back on
            apply_legacy_flags(
                &mut o,
                &args(&["--synth-ladder-rate", "--synth-osc-pre-filter"]),
            );
            assert!(o.synth_ladder_rate && o.synth_osc_pre_filter);
        }
    }

    #[test]
    fn legacy_fx_ports_restores_the_d163_ports_in_both_modes() {
        use nord_core::fx::FirmwareFx;
        let mut o = FirmwareOptions::default();
        apply_legacy_flags(&mut o, &args(&[]));
        assert_eq!(o.fx, FirmwareFx::DEFAULT);
        apply_legacy_flags(&mut o, &args(&["--legacy-fx-ports"]));
        assert_eq!(o.fx, FirmwareFx::PRE_PARITY);
        let mut fw = FirmwareOptions::firmware_all();
        apply_legacy_flags(&mut fw, &args(&["--legacy-fx-ports"]));
        assert_eq!(fw.fx, FirmwareFx::PRE_PARITY, "D410: DEFAULT == ALL");
    }

    #[test]
    fn legacy_lp24_turns_the_d325_default_off_in_both_modes() {
        for mut o in [FirmwareOptions::default(), FirmwareOptions::firmware_all()] {
            assert!(o.fx.lp24);
            apply_legacy_flags(&mut o, &args(&["--legacy-lp24"]));
            assert!(!o.fx.lp24 && o.fx.eq);
        }
        // Together with `--legacy-fx-ports` both apply (the ports test runs first).
        let mut o = FirmwareOptions::default();
        apply_legacy_flags(&mut o, &args(&["--legacy-lp24", "--legacy-fx-ports"]));
        assert_eq!(o.fx, nord_core::fx::FirmwareFx::PRE_PARITY);
    }

    #[test]
    fn legacy_synth_resonance_turns_the_d223_default_off_in_both_modes() {
        for mut o in [FirmwareOptions::default(), FirmwareOptions::firmware_all()] {
            apply_legacy_flags(&mut o, &args(&[]));
            assert!(o.synth_fw_resonance);
            apply_legacy_flags(&mut o, &args(&["--legacy-synth-resonance"]));
            assert!(!o.synth_fw_resonance);
        }
    }

    #[test]
    fn legacy_synth_osc_env_morph_turns_the_d321_default_off_in_both_modes() {
        for mut o in [FirmwareOptions::default(), FirmwareOptions::firmware_all()] {
            apply_legacy_flags(&mut o, &args(&[]));
            assert!(o.synth_osc_env_morph);
            apply_legacy_flags(&mut o, &args(&["--legacy-synth-osc-env-morph"]));
            assert!(!o.synth_osc_env_morph);
        }
    }

    #[test]
    fn legacy_synth_lfo_law_turns_the_d326_default_off_in_both_modes() {
        for mut o in [FirmwareOptions::default(), FirmwareOptions::firmware_all()] {
            apply_legacy_flags(&mut o, &args(&[]));
            assert!(o.synth_fw_lfo_law);
            apply_legacy_flags(&mut o, &args(&["--legacy-synth-lfo-law"]));
            assert!(!o.synth_fw_lfo_law);
        }
    }

    #[test]
    fn no_synth_ladder_law_turns_the_d276_default_off_in_both_modes() {
        for mut o in [FirmwareOptions::default(), FirmwareOptions::firmware_all()] {
            apply_legacy_flags(&mut o, &args(&[]));
            assert!(o.synth_ladder_law);
            apply_legacy_flags(&mut o, &args(&["--no-synth-ladder-law"]));
            assert!(!o.synth_ladder_law);
        }
    }

    #[test]
    fn boxxx_correction_flags_are_off_by_default_and_turn_on_in_both_modes() {
        for mut o in [FirmwareOptions::default(), FirmwareOptions::firmware_all()] {
            apply_legacy_flags(&mut o, &args(&[]));
            assert!(!o.synth_fw_adr_law && !o.synth_noise_row_oracle);
            apply_legacy_flags(&mut o, &args(&["--synth-fw-adr-law"]));
            assert!(o.synth_fw_adr_law && !o.synth_noise_row_oracle);
            apply_legacy_flags(&mut o, &args(&["--synth-noise-row-oracle"]));
            assert!(o.synth_noise_row_oracle);
        }
    }

    #[test]
    fn legacy_fx_rate_turns_the_rate_match_off_in_both_modes_and_is_on_by_default() {
        for mut o in [FirmwareOptions::default(), FirmwareOptions::firmware_all()] {
            apply_legacy_flags(&mut o, &args(&[]));
            assert!(o.fx_rate_match);
            apply_legacy_flags(&mut o, &args(&["--legacy-fx-rate"]));
            assert!(!o.fx_rate_match);
        }
    }

    #[test]
    fn the_gate_is_default_no_arp_gate_opts_out_and_legacy_arp_wins() {
        let mut o = FirmwareOptions::default();
        apply_legacy_flags(&mut o, &args(&["--no-arp-gate"]));
        assert!(o.arp_firmware && !o.arp_firmware_gate);
        let mut o = FirmwareOptions::default();
        apply_legacy_flags(&mut o, &args(&["--arp-fw-gate"]));
        assert!(o.arp_firmware && o.arp_firmware_gate);
        apply_legacy_flags(&mut o, &args(&["--arp-fw-gate", "--legacy-arp"]));
        assert!(!o.arp_firmware && !o.arp_firmware_gate);
    }

    #[test]
    fn controller_events_send_only_the_given_controllers() {
        assert!(controller_events(None, None, None).is_empty());
        let ev = controller_events(Some(127), Some(64), Some(200));
        assert_eq!(ev.len(), 3);
        assert!(ev.iter().all(|e| e.frame == 0));
        assert!(matches!(
            ev[0].event,
            MidiEvent::ControlChange {
                controller: 1,
                value: 127,
                ..
            }
        ));
        assert!(matches!(
            ev[1].event,
            MidiEvent::ControlChange {
                controller: 11,
                value: 127,
                ..
            }
        ));
        assert!(matches!(
            ev[2].event,
            MidiEvent::ChannelAftertouch { pressure: 64, .. }
        ));
    }

    #[test]
    fn the_knob_words_flag_is_opt_in() {
        let mut o = FirmwareOptions::default();
        apply_legacy_flags(&mut o, &[]);
        assert!(!o.synth_knob_words);
        apply_legacy_flags(&mut o, &["--synth-knob-words".to_string()]);
        assert!(o.synth_knob_words);
    }

    #[test]
    fn the_fixed_osc_ctrl_flag_is_opt_in() {
        let mut o = FirmwareOptions::default();
        apply_legacy_flags(&mut o, &[]);
        assert!(!o.synth_fixed_osc_ctrl);
        apply_legacy_flags(&mut o, &["--synth-fixed-osc-ctrl".to_string()]);
        assert!(o.synth_fixed_osc_ctrl);
    }

    #[test]
    fn the_stage_unison_flag_is_opt_in() {
        let mut o = FirmwareOptions::default();
        apply_legacy_flags(&mut o, &[]);
        assert!(!o.synth_stage_unison);
        apply_legacy_flags(&mut o, &["--synth-stage-unison".to_string()]);
        assert!(o.synth_stage_unison);
    }

    #[test]
    fn the_unipolar_lfo_flag_is_opt_in() {
        let mut o = FirmwareOptions::default();
        apply_legacy_flags(&mut o, &[]);
        assert!(!o.synth_lfo_unipolar);
        apply_legacy_flags(&mut o, &["--synth-lfo-unipolar".to_string()]);
        assert!(o.synth_lfo_unipolar);
    }

    #[test]
    fn the_glide_law_flag_is_opt_in() {
        let mut o = FirmwareOptions::default();
        apply_legacy_flags(&mut o, &[]);
        assert!(!o.synth_glide_law);
        apply_legacy_flags(&mut o, &["--synth-glide-law".to_string()]);
        assert!(o.synth_glide_law);
    }

    #[test]
    fn the_arp_accent_law_flag_is_opt_in() {
        let mut o = FirmwareOptions::default();
        apply_legacy_flags(&mut o, &[]);
        assert!(!o.synth_arp_accent_law);
        apply_legacy_flags(&mut o, &["--synth-arp-accent-law".to_string()]);
        assert!(o.synth_arp_accent_law);
    }

    #[test]
    fn the_arp_range_law_flag_is_opt_in() {
        let mut o = FirmwareOptions::default();
        apply_legacy_flags(&mut o, &[]);
        assert!(!o.synth_arp_range_law);
        apply_legacy_flags(&mut o, &["--synth-arp-range-law".to_string()]);
        assert!(o.synth_arp_range_law);
    }

    #[test]
    fn the_fm_unison_flag_is_opt_in() {
        let mut o = FirmwareOptions::default();
        apply_legacy_flags(&mut o, &[]);
        assert!(!o.synth_fm_unison);
        apply_legacy_flags(&mut o, &["--synth-fm-unison".to_string()]);
        assert!(o.synth_fm_unison);
    }

    #[test]
    fn the_octave_limit_flag_is_opt_in() {
        let mut o = FirmwareOptions::default();
        apply_legacy_flags(&mut o, &[]);
        assert!(!o.synth_octave_limit);
        apply_legacy_flags(&mut o, &["--synth-octave-limit".to_string()]);
        assert!(o.synth_octave_limit);
    }
}
