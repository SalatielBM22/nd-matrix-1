//! The firmware reverb routines (opt-in `FirmwareFx::reverb`) run at the DSP frame rate
//! `F = 43,402.34 Hz` behind the rate match (D410): their delay lines are counted in DSP frames, so per host frame at 48 kHz every
//! echo and the tail would come `48000 / F = 1.106` times early.

use super::*;

fn hall(rate_match: bool) -> LayerFxChain {
    let mut fx = LayerFxChain::new(48_000.0);
    fx.firmware_fx.reverb = true; // opt-in until the default flips (D410)
    fx.set_fx_rate_match(rate_match);
    fx.reverb_model = ReverbModel::Hall;
    fx.reverb_mix = 1.0;
    fx
}

/// Host frames until the wet impulse response first reaches 5 % of its peak.
fn first_echo(fx: &mut LayerFxChain, n: usize) -> usize {
    let ir: Vec<f32> = (0..n)
        .map(|k| fx.process_frame([f32::from(k == 0); 2])[0])
        .collect();
    let peak = ir[400..].iter().fold(0.0f32, |m, v| m.max(v.abs()));
    400 + ir[400..]
        .iter()
        .position(|v| v.abs() >= 0.05 * peak)
        .unwrap()
}

#[test]
fn the_rate_match_delays_the_first_echo_by_the_frame_rate_ratio() {
    let per_host_frame = first_echo(&mut hall(false), 20_000) as f64;
    let at_f = first_echo(&mut hall(true), 20_000) as f64;
    let ratio = at_f / per_host_frame;
    // VERIFIED ratio 48000 / 43402.34 = 1.1059; 2 % margin for the kernel latency and the 5 % rule
    assert!(
        (ratio - 1.1059).abs() < 0.02,
        "{per_host_frame} -> {at_f}: {ratio}"
    );
}

#[test]
fn legacy_fx_rate_keeps_the_per_host_frame_reverb_and_the_switch_toggles_both_converters() {
    let mut fx = hall(true);
    assert!(fx.fx_rate_match() && fx.fw_rate_match_rvb.is_some());
    fx.set_fx_rate_match(false);
    assert!(!fx.fx_rate_match() && fx.fw_rate_match_rvb.is_none());
    fx.set_fx_rate_match(true);
    assert!(fx.fw_rate_match_rvb.is_some());
}

#[test]
fn the_rate_matched_routines_stay_finite_for_all_ten_types_and_every_colour() {
    // 5 multi-tap models and Spring, each with and without the variation = the 12 `kRvbType`
    // values 0 to 11; every `ReverbColor` of the routines
    let models = [
        ReverbModel::Spring,
        ReverbModel::Booth,
        ReverbModel::Room,
        ReverbModel::Stage,
        ReverbModel::Hall,
        ReverbModel::Cathedral,
    ];
    let colours = [
        ReverbColor::Normal,
        ReverbColor::Dark,
        ReverbColor::Bright,
        ReverbColor::Chorale,
    ];
    for model in models {
        for var in [false, true] {
            for color in colours {
                let mut fx = hall(true);
                fx.reverb_model = model;
                fx.reverb_variation = var;
                fx.reverb_color = color;
                for k in 0..20_000 {
                    let [l, r] = fx.process_frame([f32::from(k == 0); 2]);
                    assert!(
                        l.is_finite() && r.is_finite() && l.abs() < 4.0 && r.abs() < 4.0,
                        "{model:?} var {var} {color:?} frame {k}"
                    );
                }
            }
        }
    }
}
