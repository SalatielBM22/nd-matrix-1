//! Tests of the per-port FX selection, the Leslie / Farfisa / sample switches of
//! `FirmwareOptions::apply_exact` (the GUI path) and the summary naming.

use super::*;
use crate::fx::{FirmwareFx, RingAdvance};

fn args(v: &[&str]) -> Vec<String> {
    v.iter().map(|s| s.to_string()).collect()
}

fn from_args_no_env(a: &[String]) -> Result<FirmwareOptions, String> {
    FirmwareOptions::from_args_with_env(a, None)
}

#[test]
fn fx_ports_flag_selects_exactly_the_listed_ports() {
    let o = from_args_no_env(&args(&["--firmware-fx-ports", "reverb"])).unwrap();
    assert_eq!(
        o.fx.ports_on().len(),
        8,
        "the default has every port (D410)"
    );
    let s = o.summary();
    assert_eq!(s, "defaults", "the reverb ports are defaults since D410");
    // `--legacy-reverb` wins over a port list (D410), the PARITY ports are not options (D173).
    let o = from_args_no_env(&args(&["--legacy-reverb", "--firmware-fx-ports", "reverb"])).unwrap();
    assert_eq!(o.fx.ports_on().len(), 6, "PARITY, the opt-out wins");
    let s = o.summary();
    assert!(s.contains("legacy-reverb"), "{s}");
    assert!(!s.contains("fx "), "not every port: {s}");
    assert!(
        !s.contains("mod1") && !s.contains("eq") && !s.contains("mod2"),
        "the PARITY ports are defaults, not options (D173): {s}"
    );
    // `--legacy-fx-ports` wins over a port list, like `--legacy-mod2`.
    let l = from_args_no_env(&args(&[
        "--firmware-fx-ports",
        "mod1,eq,compressor",
        "--legacy-fx-ports",
    ]))
    .unwrap();
    assert_eq!(l.fx.ports_on(), ["mod2"]);
    assert!(from_args_no_env(&args(&["--firmware-fx-ports", "x"])).is_err());
    let all = from_args_no_env(&args(&["--firmware-fx"])).unwrap();
    assert_eq!(all.fx, FirmwareFx::ALL);
    assert_eq!(
        all.summary(),
        "defaults",
        "every port is the default since D410"
    );
}

#[test]
fn apply_exact_sets_and_clears_individual_fx_ports() {
    let mut e = Stage4Engine::new(48_000.0);
    let mut o = FirmwareOptions {
        fx: FirmwareFx::PRE_PARITY,
        ..FirmwareOptions::default()
    };
    o.fx.reverb = true;
    o.apply_exact(&mut e);
    assert!(e
        .fx_chains
        .iter()
        .all(|c| c.firmware_fx.mod2 && c.firmware_fx.reverb && !c.firmware_fx.eq));
    o.fx.mod2 = false;
    o.apply_exact(&mut e);
    assert!(e
        .fx_chains
        .iter()
        .all(|c| !c.firmware_fx.mod2 && c.firmware_fx.reverb));
    o.apply_to(&mut e);
    assert!(e.fx_chains.iter().all(|c| c.firmware_fx.reverb));
}

#[test]
fn apply_exact_switches_the_firmware_leslie_on_and_off_and_keeps_its_state() {
    let mut e = Stage4Engine::new(48_000.0);
    let mut o = FirmwareOptions {
        leslie_firmware: true,
        leslie_ring: RingAdvance::PASS_RESET8,
        leslie_gain_mdb: 6_000,
        ..Default::default()
    };
    o.apply_exact(&mut e);
    assert_eq!(
        e.organ_a.leslie_fw.as_ref().map(|l| l.ring()),
        Some(RingAdvance::PASS_RESET8)
    );
    assert!((e.organ_b.leslie_gain - 1.9953).abs() < 1e-3);
    let p = e.organ_a.leslie_fw.as_deref().unwrap() as *const _;
    o.apply_exact(&mut e);
    assert_eq!(
        e.organ_a.leslie_fw.as_deref().unwrap() as *const _,
        p,
        "same options keep the processor (and its rotor state)"
    );
    o.leslie_ring = RingAdvance::FROZEN;
    o.apply_exact(&mut e);
    assert_eq!(
        e.organ_a.leslie_fw.as_ref().map(|l| l.ring()),
        Some(RingAdvance::FROZEN)
    );
    assert!(o
        .summary()
        .contains("leslie=firmware ring=frozen gain=+6.0dB"));
    FirmwareOptions::default().apply_exact(&mut e);
    assert!(e.organ_a.leslie_fw.is_none() && e.organ_b.leslie_fw.is_none());
    assert_eq!(e.organ_a.leslie_gain, 1.0);
}

#[test]
fn apply_exact_round_trips_farfisa_sample_and_piano_law_switches() {
    let mut e = Stage4Engine::new(48_000.0);
    let o = FirmwareOptions {
        farfisa_processor: Some(true),
        piano_layer_law: false,
        sample_kernel_key: false,
        sample_pitch_fw: true,
        ..Default::default()
    };
    o.apply_exact(&mut e);
    assert!(e.organ_a.farfisa_processor && e.organ_b.farfisa_processor);
    assert!(!e.piano_a.firmware_layer_law && !e.piano_b.firmware_layer_law);
    assert!(!e.synth_c.sample_kernel_by_key && e.synth_a.sample_pitch_fw);
    FirmwareOptions {
        farfisa_processor: Some(false),
        ..Default::default()
    }
    .apply_exact(&mut e);
    assert!(!e.organ_a.farfisa_processor && e.piano_a.firmware_layer_law);
    assert!(e.synth_c.sample_kernel_by_key && !e.synth_a.sample_pitch_fw);
}

#[test]
fn leslie_drive_parses_and_reaches_both_organ_layers() {
    let args = |v: &str| {
        vec![
            "--leslie".into(),
            "firmware".into(),
            "--leslie-drive".into(),
            v.into(),
        ]
    };
    assert!(
        FirmwareOptions::from_args(&args("program"))
            .unwrap()
            .leslie_drive
    );
    assert!(
        !FirmwareOptions::from_args(&args("boot"))
            .unwrap()
            .leslie_drive
    );
    assert!(FirmwareOptions::from_args(&args("x")).is_err());
    let mut e = Stage4Engine::new(48_000.0);
    let o = FirmwareOptions::from_args(&args("program")).unwrap();
    o.apply_exact(&mut e);
    assert!(e.organ_a.leslie_fw_drive && e.organ_b.leslie_fw_drive);
    assert!(o.summary().contains("drive=program"));
    let mut e2 = Stage4Engine::new(48_000.0);
    o.apply_to(&mut e2);
    assert!(e2.organ_a.leslie_fw_drive);
}

#[test]
fn leslie_ring_names_invert_the_parser() {
    for n in ["firmware", "advance", "frozen"] {
        assert_eq!(leslie_ring_name(parse_leslie_ring(n).unwrap()), n);
    }
    assert_eq!(
        leslie_ring_name(RingAdvance {
            stride: 1,
            period: 3
        }),
        "custom"
    );
}

#[test]
fn apply_exact_switches_the_b3_bass_processor_on_and_off() {
    let mut e = Stage4Engine::new(48_000.0);
    let on = FirmwareOptions {
        b3_bass_processor: Some(true),
        ..Default::default()
    };
    on.apply_exact(&mut e);
    assert!(e.organ_a.b3_bass_processor_on() && e.organ_b.b3_bass_processor_on());
    on.apply_exact(&mut e);
    assert!(e.organ_a.b3_bass_processor_on(), "repeat keeps it on");
    FirmwareOptions::default().apply_exact(&mut e);
    assert!(!e.organ_a.b3_bass_processor_on() && !e.organ_b.b3_bass_processor_on());
}

#[test]
fn apply_to_and_apply_exact_switch_the_b3_processor_on_and_off() {
    let mut e = Stage4Engine::new(48_000.0);
    let on = FirmwareOptions {
        b3_processor: Some(true),
        ..Default::default()
    };
    on.apply_to(&mut e);
    assert!(e.organ_a.b3_processor_on() && e.organ_b.b3_processor_on());
    FirmwareOptions::default().apply_exact(&mut e);
    assert!(!e.organ_a.b3_processor_on() && !e.organ_b.b3_processor_on());
    on.apply_exact(&mut e);
    assert!(
        e.organ_a.b3_processor_on(),
        "apply_exact switches it on too"
    );
    assert!(
        !e.organ_a.b3_bass_processor_on(),
        "the Bass stage stays off"
    );
}

#[test]
fn fx_defaults_flag_is_opt_in_and_sets_the_firmware_words() {
    assert!(
        !FirmwareOptions::default().fx_defaults,
        "the flag stays opt-in; its words are the engine default since D308 and D410"
    );
    let o = FirmwareOptions::from_args(&args(&["--fx-defaults-firmware"])).unwrap();
    assert!(o.fx_defaults && o.summary().contains("fx-defaults"));
    let mut e = Stage4Engine::new(48_000.0);
    assert_eq!(e.fx_chains[0].delay_time_ms, 250.0);
    let before_rvb = e.fx_chains[0].reverb_mix;
    assert!((before_rvb - 0.299213).abs() < 1e-5, "D410");
    o.apply_to(&mut e);
    assert!(e
        .fx_chains
        .iter()
        .all(|c| c.delay_time_ms == 250.0 && (c.reverb_mix - 0.299213).abs() < 1e-5));
    let mut plain = Stage4Engine::new(48_000.0);
    FirmwareOptions::default().apply_to(&mut plain);
    assert_eq!(plain.fx_chains[0].reverb_mix, before_rvb);
}

#[test]
fn the_firmware_pump_is_the_default_and_legacy_pump_restores_the_engine_model() {
    // D134: on by default on every chain, `--legacy-pump` turns it off (both apply paths), also
    // together with `--firmware-fx`; it shows in the summary.
    let mut e = Stage4Engine::new(48_000.0);
    assert!(e.fx_chains.iter().all(|c| c.firmware_fx.pump));
    let o = FirmwareOptions::from_args(&args(&["--legacy-pump"])).unwrap();
    assert!(o.legacy_pump && o.summary().contains("legacy-pump"));
    o.apply_to(&mut e);
    assert!(e.fx_chains.iter().all(|c| !c.firmware_fx.pump));
    let mut g = Stage4Engine::new(48_000.0);
    o.apply_exact(&mut g);
    assert!(g
        .fx_chains
        .iter()
        .all(|c| !c.firmware_fx.pump && c.firmware_fx.amp));
    let both = FirmwareOptions::from_args(&args(&["--firmware-fx", "--legacy-pump"])).unwrap();
    let mut h = Stage4Engine::new(48_000.0);
    both.apply_to(&mut h);
    assert!(h
        .fx_chains
        .iter()
        .all(|c| !c.firmware_fx.pump && c.firmware_fx.mod1));
    assert!(!FirmwareOptions::from_args(&args(&[])).unwrap().legacy_pump);
}

#[test]
fn mod2_is_the_default_and_legacy_mod2_turns_it_off() {
    let d = FirmwareOptions::default();
    assert!(d.fx.mod2 && d.summary() == "defaults", "{}", d.summary());
    assert_eq!(d.fx, FirmwareFx::DEFAULT);
    let l = FirmwareOptions::from_args(&args(&["--legacy-mod2"])).unwrap();
    assert!(
        !l.fx.mod2 && l.fx.eq,
        "--legacy-mod2 only turns Mod 2 off since D173"
    );
    assert!(l.summary().contains("legacy-mod2"), "{}", l.summary());
    // `--legacy-mod2` wins over a port list given before it, and `--legacy-all` restores the old FX default.
    let w = FirmwareOptions::from_args(&args(&["--firmware-fx-ports", "mod2,eq", "--legacy-mod2"]))
        .unwrap();
    assert!(!w.fx.mod2 && w.fx.eq);
    assert_eq!(FirmwareOptions::legacy_all().fx, FirmwareFx::LEGACY);
    let mut e = Stage4Engine::new(48_000.0);
    l.apply_to(&mut e);
    assert!(e.fx_chains.iter().all(|c| !c.firmware_fx.mod2));
    d.apply_to(&mut e);
    assert!(e.fx_chains.iter().all(|c| c.firmware_fx.mod2));
}

#[test]
fn the_parity_ports_are_the_default_and_legacy_fx_ports_opts_out() {
    // D173: every firmware FX port but the two reverb ports is on in a new engine; D410 adds the
    // reverb ports (the PARITY set is what `--legacy-reverb` restores).
    let e = Stage4Engine::new(48_000.0);
    assert!(e
        .fx_chains
        .iter()
        .all(|c| c.firmware_fx == FirmwareFx::DEFAULT));
    let d = FirmwareOptions::default();
    assert_eq!(d.fx, FirmwareFx::ALL);
    assert_eq!(d.fx.ports_on().len(), 8);
    assert!(
        d.fx.reverb && d.fx.reverb_mix,
        "the reverb ports are on (D410)"
    );
    // The opt-out restores the amp and Mod 2 default of D163 to D170, in the options and the engine.
    let l = FirmwareOptions::from_args(&args(&["--legacy-fx-ports"])).unwrap();
    assert_eq!(l.fx, FirmwareFx::PRE_PARITY);
    assert!(l.summary().contains("legacy-fx-ports"), "{}", l.summary());
    let mut e = Stage4Engine::new(48_000.0);
    l.apply_to(&mut e);
    assert!(e
        .fx_chains
        .iter()
        .all(|c| c.firmware_fx == FirmwareFx::PRE_PARITY));
    d.apply_to(&mut e);
    assert!(e
        .fx_chains
        .iter()
        .all(|c| c.firmware_fx == FirmwareFx::DEFAULT));
    // `--legacy-all` still restores the amp-only default of before D163.
    assert_eq!(FirmwareOptions::legacy_all().fx, FirmwareFx::LEGACY);
    // The opt-out wins over a port list, and `--legacy-mod2` on top removes Mod 2 as well.
    let w = FirmwareOptions::from_args(&args(&["--legacy-fx-ports", "--legacy-mod2"])).unwrap();
    assert!(!w.fx.mod2 && !w.fx.eq && w.fx.amp);
}

#[test]
fn legacy_all_and_the_opt_out_flags_restore_every_default_flip() {
    // Mod 2 (D163), the firmware arpeggiator walk and the firmware morph (D166) are on by default.
    let d = FirmwareOptions::default();
    assert!(d.fx.mod2 && d.arp_firmware && d.firmware_morph);
    let l = FirmwareOptions::legacy_all();
    assert!(!l.fx.mod2 && !l.arp_firmware && !l.firmware_morph);
    assert_eq!(from_args_no_env(&args(&["--legacy-all"])).unwrap(), l);
    let s = from_args_no_env(&args(&["--legacy-mod2", "--legacy-arp", "--legacy-morph"]))
        .unwrap()
        .summary();
    for flag in ["legacy-mod2", "legacy-arp", "legacy-morph"] {
        assert!(s.contains(flag), "{flag} missing from {s}");
    }
}

#[test]
fn b3_bass_exact_flag_parses_and_switches_both_organ_layers() {
    let o = FirmwareOptions::from_args(&["--b3-bass-exact".into(), "on".into()]).unwrap();
    assert_eq!(o.b3_bass_exact, Some(true));
    let mut e = Stage4Engine::new(48_000.0);
    assert!(
        !e.organ_a.b3_bass_exact_on(),
        "the fast routines are the default"
    );
    o.apply_exact(&mut e);
    assert!(e.organ_a.b3_bass_exact_on() && e.organ_b.b3_bass_exact_on());
    FirmwareOptions {
        b3_bass_exact: Some(false),
        ..Default::default()
    }
    .apply_exact(&mut e);
    assert!(!e.organ_a.b3_bass_exact_on() && !e.organ_b.b3_bass_exact_on());
}

#[test]
fn wired_word_flags_parse_summarize_and_apply() {
    let d = FirmwareOptions::default();
    for c in [&d, &FirmwareOptions::firmware_all()] {
        assert!(!c.fx.compressor_response && !c.fx.delay_swing && !c.fx.delay_ping_pong);
    }
    let flags = [
        "--fx-compressor-response",
        "--fx-delay-ping-pong",
        "--fx-delay-swing",
    ];
    let o = FirmwareOptions::from_args(&args(&flags)).unwrap();
    assert!(o.fx.compressor_response && o.fx.delay_swing && o.fx.delay_ping_pong);
    for f in flags {
        assert!(o.summary().contains(f.trim_start_matches('-')), "{f}");
    }
    let mut e = crate::engine::Stage4Engine::new(48_000.0);
    d.apply_to(&mut e);
    assert!(e
        .fx_chains
        .iter()
        .all(|c| !c.firmware_fx.delay_swing && !c.firmware_fx.delay_ping_pong));
    o.apply_to(&mut e);
    assert!(e.fx_chains.iter().all(|c| c.firmware_fx.compressor_response
        && c.firmware_fx.delay_ping_pong
        && c.firmware_fx.delay_swing));
}

#[test]
fn rotary_cabinet_is_off_by_default_and_reaches_both_organ_layers() {
    let on = |v: &str| vec!["--rotary-cabinet".into(), v.into()];
    assert!(!FirmwareOptions::default().rotary_cabinet);
    assert!(FirmwareOptions::from_args(&on("off")).is_ok());
    assert!(FirmwareOptions::from_args(&on("x")).is_err());
    let o = FirmwareOptions::from_args(&on("on")).unwrap();
    assert!(o.rotary_cabinet && o.summary().contains("rotary-cabinet=on"));
    let mut e = Stage4Engine::new(48_000.0);
    assert!(e.organ_a.rotary_cabinet.is_none());
    o.apply_exact(&mut e);
    assert!(e.organ_a.rotary_cabinet.is_some() && e.organ_b.rotary_cabinet.is_some());
    FirmwareOptions::default().apply_exact(&mut e);
    assert!(e.organ_a.rotary_cabinet.is_none());
    let mut e2 = Stage4Engine::new(48_000.0);
    o.apply_to(&mut e2);
    assert!(e2.organ_a.rotary_cabinet.is_some());
}

#[test]
fn reapplying_rotary_cabinet_keeps_the_filter_history() {
    let o = FirmwareOptions::from_args(&["--rotary-cabinet".into(), "on".into()]).unwrap();
    for exact in [true, false] {
        let mut e = Stage4Engine::new(48_000.0);
        o.apply_exact(&mut e);
        let c = e.organ_a.rotary_cabinet.as_mut().unwrap();
        let warm = c.process([1.0, 1.0]);
        if exact {
            o.apply_exact(&mut e);
        } else {
            o.apply_to(&mut e);
        }
        let mut fresh = crate::organ::rotary_cabinet::RotaryCabinet::new(48_000.0);
        let _ = fresh.process([1.0, 1.0]);
        let kept = e
            .organ_a
            .rotary_cabinet
            .as_mut()
            .unwrap()
            .process([0.0, 0.0]);
        assert_eq!(kept, fresh.process([0.0, 0.0]), "{warm:?}");
    }
}

#[test]
fn to_rotary_bypass_is_off_by_default_and_reaches_every_fx_chain() {
    assert!(!FirmwareOptions::default().fx.to_rotary_no_drive);
    let o = FirmwareOptions::from_args(&args(&["--fx-to-rotary-bypass"])).unwrap();
    assert!(o.fx.to_rotary_no_drive && o.summary().contains("fx-to-rotary-bypass"));
    let mut e = crate::engine::Stage4Engine::new(48_000.0);
    o.apply_to(&mut e);
    assert!(e.fx_chains.iter().all(|c| c.firmware_fx.to_rotary_no_drive));
}

#[test]
fn clean_drive_is_on_by_default_and_the_legacy_flag_reaches_every_fx_chain() {
    let d = FirmwareOptions::default();
    assert!(d.fx.clean_drive && !d.summary().contains("clean-drive"));
    let o = FirmwareOptions::from_args(&args(&["--legacy-clean-drive"])).unwrap();
    assert!(!o.fx.clean_drive && o.summary().contains("legacy-clean-drive"));
    let mut e = crate::engine::Stage4Engine::new(48_000.0);
    assert!(e.fx_chains.iter().all(|c| c.firmware_fx.clean_drive));
    o.apply_to(&mut e);
    assert!(e.fx_chains.iter().all(|c| !c.firmware_fx.clean_drive));
    let p = FirmwareOptions::from_args(&args(&["--legacy-fx-ports"])).unwrap();
    assert!(!p.fx.clean_drive && !p.summary().contains("legacy-clean-drive"));
}

#[test]
fn eq_comp_rate_is_off_by_default_and_reaches_every_fx_chain() {
    assert!(!FirmwareOptions::default().fx.eq_comp_rate);
    let o = FirmwareOptions::from_args(&args(&["--fx-eq-comp-rate"])).unwrap();
    assert!(o.fx.eq_comp_rate && o.summary().contains("fx-eq-comp-rate"));
    let mut e = crate::engine::Stage4Engine::new(48_000.0);
    o.apply_to(&mut e);
    assert!(e.fx_chains.iter().all(|c| c.firmware_fx.eq_comp_rate));
}

#[test]
fn eq_unit_calls_is_off_by_default_and_reaches_every_fx_chain() {
    assert!(!FirmwareOptions::default().fx.eq_unit_calls);
    let o = FirmwareOptions::from_args(&args(&["--eq-unit-calls"])).unwrap();
    assert!(o.fx.eq_unit_calls && o.summary().contains("eq-unit-calls"));
    let mut e = crate::engine::Stage4Engine::new(48_000.0);
    o.apply_to(&mut e);
    assert!(e.fx_chains.iter().all(|c| c.firmware_fx.eq_unit_calls));
    // the synth chains are the ones that change: their unit gives 4 frames per call
    let frames: Vec<usize> = e.fx_chains.iter().map(|c| c.mod1_unit_frames).collect();
    assert_eq!(frames, [2, 2, 2, 2, 4, 4, 4]);
}

#[test]
fn eq_word_laws_is_off_by_default_and_reaches_every_fx_chain() {
    assert!(!FirmwareOptions::default().fx.eq_word_laws);
    let o = FirmwareOptions::from_args(&args(&["--eq-word-laws"])).unwrap();
    assert!(o.fx.eq_word_laws && o.summary().contains("eq-word-laws"));
    let mut e = crate::engine::Stage4Engine::new(48_000.0);
    o.apply_to(&mut e);
    assert!(e.fx_chains.iter().all(|c| c.firmware_fx.eq_word_laws));
}

#[test]
fn mod1_rate_morph_is_off_by_default_and_reaches_every_fx_chain() {
    assert!(!FirmwareOptions::default().fx.mod1_rate_morph);
    let o = FirmwareOptions::from_args(&args(&["--fx-mod1-rate-morph"])).unwrap();
    assert!(o.fx.mod1_rate_morph && o.summary().contains("fx-mod1-rate-morph"));
    let mut e = crate::engine::Stage4Engine::new(48_000.0);
    o.apply_to(&mut e);
    assert!(e.fx_chains.iter().all(|c| c.firmware_fx.mod1_rate_morph));
}

#[test]
fn delay_line_is_off_by_default_and_reaches_every_fx_chain() {
    assert!(!FirmwareOptions::default().fx.delay_line);
    let o = FirmwareOptions::from_args(&args(&["--fx-delay-line"])).unwrap();
    assert!(o.fx.delay_line && o.summary().contains("fx-delay-line"));
    let mut e = crate::engine::Stage4Engine::new(48_000.0);
    o.apply_to(&mut e);
    assert!(e.fx_chains.iter().all(|c| c.firmware_fx.delay_line));
}

#[test]
fn delay_fb_space_is_off_by_default_and_reaches_every_fx_chain() {
    assert!(!FirmwareOptions::default().fx.delay_fb_space);
    assert!(!FirmwareOptions::firmware_all().fx.delay_fb_space);
    let o = FirmwareOptions::from_args(&args(&["--fx-delay-fb-space"])).unwrap();
    assert!(o.fx.delay_fb_space && o.summary().contains("fx-delay-fb-space"));
    let mut e = crate::engine::Stage4Engine::new(48_000.0);
    o.apply_to(&mut e);
    assert!(e.fx_chains.iter().all(|c| c.firmware_fx.delay_fb_space));
}

#[test]
fn delay_fb_vibe_is_off_by_default_and_reaches_every_fx_chain() {
    assert!(!FirmwareOptions::default().fx.delay_fb_vibe);
    assert!(!FirmwareOptions::firmware_all().fx.delay_fb_vibe);
    let o = FirmwareOptions::from_args(&args(&["--fx-delay-fb-vibe"])).unwrap();
    assert!(o.fx.delay_fb_vibe && o.summary().contains("fx-delay-fb-vibe"));
    let mut e = crate::engine::Stage4Engine::new(48_000.0);
    o.apply_to(&mut e);
    assert!(e.fx_chains.iter().all(|c| c.firmware_fx.delay_fb_vibe));
}

#[test]
fn delay_fb_flam_is_off_by_default_and_reaches_every_fx_chain() {
    assert!(!FirmwareOptions::default().fx.delay_fb_flam);
    assert!(!FirmwareOptions::firmware_all().fx.delay_fb_flam);
    let o = FirmwareOptions::from_args(&args(&["--fx-delay-fb-flam"])).unwrap();
    assert!(o.fx.delay_fb_flam && o.summary().contains("fx-delay-fb-flam"));
    let mut e = crate::engine::Stage4Engine::new(48_000.0);
    o.apply_to(&mut e);
    assert!(e.fx_chains.iter().all(|c| c.firmware_fx.delay_fb_flam));
}

#[test]
fn spring_color_is_off_by_default_and_reaches_every_fx_chain() {
    assert!(!FirmwareOptions::default().fx.spring_color);
    let o = FirmwareOptions::from_args(&args(&["--fx-spring-color"])).unwrap();
    assert!(o.fx.spring_color && o.summary().contains("fx-spring-color"));
    let mut e = crate::engine::Stage4Engine::new(48_000.0);
    o.apply_to(&mut e);
    assert!(e.fx_chains.iter().all(|c| c.firmware_fx.spring_color));
}

#[test]
fn delay_fb_rate_is_off_by_default_and_reaches_every_fx_chain() {
    assert!(!FirmwareOptions::default().fx.delay_fb_unit_rate);
    assert!(!FirmwareOptions::firmware_all().fx.delay_fb_unit_rate);
    let o = FirmwareOptions::from_args(&args(&["--fx-delay-fb-rate"])).unwrap();
    assert!(o.fx.delay_fb_unit_rate && o.summary().contains("fx-delay-fb-rate"));
    let mut e = crate::engine::Stage4Engine::new(48_000.0);
    o.apply_to(&mut e);
    assert!(e.fx_chains.iter().all(|c| c.firmware_fx.delay_fb_unit_rate));
    FirmwareOptions::default().apply_exact(&mut e);
    assert!(e
        .fx_chains
        .iter()
        .all(|c| !c.firmware_fx.delay_fb_unit_rate));
}

#[test]
fn delay_analog_is_off_by_default_and_reaches_every_fx_chain() {
    assert!(!FirmwareOptions::default().fx.delay_analog_fw);
    let o = FirmwareOptions::from_args(&args(&["--fx-delay-analog"])).unwrap();
    assert!(o.fx.delay_analog_fw && o.summary().contains("fx-delay-analog"));
    let mut e = crate::engine::Stage4Engine::new(48_000.0);
    o.apply_to(&mut e);
    assert!(e.fx_chains.iter().all(|c| c.firmware_fx.delay_analog_fw));
}

#[test]
fn mod1_clock_is_off_by_default_and_reaches_every_fx_chain() {
    assert!(!FirmwareOptions::default().fx.mod1_clock);
    let o = FirmwareOptions::from_args(&args(&["--fx-mod1-clock"])).unwrap();
    assert!(o.fx.mod1_clock && o.summary().contains("fx-mod1-clock"));
    let mut e = crate::engine::Stage4Engine::new(48_000.0);
    o.apply_to(&mut e);
    assert!(e.fx_chains.iter().all(|c| c.firmware_fx.mod1_clock));
}

#[test]
fn delay_fb_chorus_is_off_by_default_and_reaches_every_fx_chain() {
    assert!(!FirmwareOptions::default().fx.delay_fb_chorus);
    assert!(!FirmwareOptions::firmware_all().fx.delay_fb_chorus);
    let o = FirmwareOptions::from_args(&args(&["--fx-delay-fb-chorus"])).unwrap();
    assert!(o.fx.delay_fb_chorus && o.summary().contains("fx-delay-fb-chorus"));
    let mut e = crate::engine::Stage4Engine::new(48_000.0);
    o.apply_to(&mut e);
    assert!(e.fx_chains.iter().all(|c| c.firmware_fx.delay_fb_chorus));
    FirmwareOptions::default().apply_exact(&mut e);
    assert!(e.fx_chains.iter().all(|c| !c.firmware_fx.delay_fb_chorus));
}

#[test]
fn mod_call_rate_is_off_by_default_and_reaches_every_fx_chain() {
    assert!(!FirmwareOptions::default().fx.mod_call_rate);
    assert!(!FirmwareOptions::firmware_all().fx.mod_call_rate);
    let o = FirmwareOptions::from_args(&args(&["--fx-mod-call-rate"])).unwrap();
    assert!(o.fx.mod_call_rate && o.summary().contains("fx-mod-call-rate"));
    let mut e = crate::engine::Stage4Engine::new(48_000.0);
    o.apply_to(&mut e);
    assert!(e.fx_chains.iter().all(|c| c.firmware_fx.mod_call_rate));
    FirmwareOptions::default().apply_exact(&mut e);
    assert!(e.fx_chains.iter().all(|c| !c.firmware_fx.mod_call_rate));
}

#[test]
fn reverb_sharc_bounds_is_opt_in_and_reaches_the_layer_chains() {
    let mut e = Stage4Engine::new(48_000.0);
    let off = from_args_no_env(&args(&["--firmware-fx"])).unwrap();
    assert!(!off.fx.reverb_sharc_bounds, "not in ALL");
    let on = from_args_no_env(&args(&["--fx-reverb-sharc-bounds"])).unwrap();
    on.apply_exact(&mut e);
    assert!(e
        .fx_chains
        .iter()
        .all(|c| c.firmware_fx.reverb_sharc_bounds));
    off.apply_exact(&mut e);
    assert!(e
        .fx_chains
        .iter()
        .all(|c| !c.firmware_fx.reverb_sharc_bounds));
}
