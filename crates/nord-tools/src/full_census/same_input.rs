//! The same signal through the oracle's and the native FX chain of a program with one sounding
//! source: the oracle's effects-off audio goes into the native rack of that layer, and the result
//! is compared with the oracle's effects-on audio (`docs/research/fx-same-input.md`).

use super::sounding_mask;
use nord_core::cbin::ProgramDecoded;
use nord_core::engine::Stage4Engine;
use nord_core::fx::FirmwareFx;

/// Mask bits of the organ (both layers share its effect block).
const ORGAN: u8 = 0b11;
/// Frames of silence each engine renders before the signal (**ASSUMED**: a second at 48 kHz).
const SETTLE_FRAMES: usize = 48_000;

/// The changes to the default `FirmwareFx` this harness can apply: the off-by-default switches of
/// `docs/research/fx-same-input.md` s4 by field name, and `no_clean_drive` (the `tanh` drive of
/// before D1208) and `no_delay_fb_filter` (before D1152) to take a default away.
pub const FX_SWITCHES: [&str; 20] = [
    "mod1_unit_calls",
    "compressor_first",
    "pump_clock_law",
    "compressor_response",
    "chorus_ext40",
    "no_delay_fb_filter",
    "delay_line",
    "delay_ping_pong",
    "delay_swing",
    "to_rotary_no_drive",
    "no_clean_drive",
    "eq_comp_rate",
    "mod1_rate_morph",
    "eq_unit_calls",
    "eq_word_laws",
    "delay_analog_fw",
    "spring_color",
    "mod1_clock",
    "mod_call_rate",
    "delay_fb_unit_rate",
];

/// The default ports with the changes of the comma separated `names` applied.
pub fn fx_with(names: &str) -> Result<FirmwareFx, String> {
    let mut fx = FirmwareFx::DEFAULT;
    for name in names.split(',').filter(|n| !n.is_empty()) {
        let flag = match name {
            "mod1_unit_calls" => &mut fx.mod1_unit_calls,
            "compressor_first" => &mut fx.compressor_first,
            "pump_clock_law" => &mut fx.pump_clock_law,
            "compressor_response" => &mut fx.compressor_response,
            "chorus_ext40" => &mut fx.chorus_ext40,
            "no_delay_fb_filter" => {
                fx.delay_fb_filter = false;
                continue;
            }
            "delay_line" => &mut fx.delay_line,
            "delay_ping_pong" => &mut fx.delay_ping_pong,
            "delay_swing" => &mut fx.delay_swing,
            "to_rotary_no_drive" => &mut fx.to_rotary_no_drive,
            "no_clean_drive" => {
                fx.clean_drive = false;
                continue;
            }
            "eq_comp_rate" => &mut fx.eq_comp_rate,
            "mod1_rate_morph" => &mut fx.mod1_rate_morph,
            "eq_unit_calls" => &mut fx.eq_unit_calls,
            "eq_word_laws" => &mut fx.eq_word_laws,
            "delay_analog_fw" => &mut fx.delay_analog_fw,
            "spring_color" => &mut fx.spring_color,
            "mod1_clock" => &mut fx.mod1_clock,
            "mod_call_rate" => &mut fx.mod_call_rate,
            "delay_fb_unit_rate" => &mut fx.delay_fb_unit_rate,
            _ => return Err(format!("unknown FX switch {name:?}")),
        };
        *flag = true;
    }
    Ok(fx)
}

/// The rack index of the one source that sounds, `None` with no source or more than one.
pub fn single_source(p: &ProgramDecoded) -> Option<usize> {
    let mask = sounding_mask(p);
    if mask & ORGAN != 0 {
        return (mask & !ORGAN == 0).then_some(usize::from(mask & 1 == 0));
    }
    (mask.count_ones() == 1).then(|| mask.trailing_zeros() as usize)
}

/// `input` (frames at the oracle's scale) through the racks and mix of `wet`, returned at the
/// oracle's scale. `dry` is the same program with its effects off: its gain from rack input to
/// output, measured on `input`, places the signal where the native source would feed the rack.
/// `offset_db` is how much louder the native output is than the oracle's on matched sources.
pub fn transfer(
    dry: &mut Stage4Engine,
    wet: &mut Stage4Engine,
    layer: usize,
    input: &[[f32; 2]],
    offset_db: f32,
) -> Result<Vec<[f32; 2]>, String> {
    // the mix ramps its gains in from the engine start: let both engines settle on silence
    let silence = vec![[0.0f32; 2]; SETTLE_FRAMES];
    let mut settled = vec![[0.0f32; 4]; SETTLE_FRAMES];
    dry.render_layer_input(layer, &silence, &mut settled);
    wet.render_layer_input(layer, &silence, &mut settled);
    let mut out = vec![[0.0f32; 4]; input.len()];
    dry.render_layer_input(layer, input, &mut out);
    let power = |x: f32| f64::from(x) * f64::from(x);
    let sent: f64 = input.iter().map(|f| power(f[0]) + power(f[1])).sum();
    let got: f64 = out.iter().map(|f| power(f[0]) + power(f[1])).sum();
    if sent <= 0.0 || got <= 0.0 {
        return Err("the dry rack and mix give silence".into());
    }
    let gain = (got / sent).sqrt() as f32;
    let offset = 10f32.powf(offset_db / 20.0);
    let feed: Vec<[f32; 2]> = input
        .iter()
        .map(|f| [f[0] * offset / gain, f[1] * offset / gain])
        .collect();
    wet.render_layer_input(layer, &feed, &mut out);
    Ok(out.iter().map(|f| [f[0] / offset, f[1] / offset]).collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn input() -> Vec<[f32; 2]> {
        (0..8000)
            .map(|i| [(i as f32 * 0.07).sin() * 0.05; 2])
            .collect()
    }

    /// RMS of the second half, past the delay of the path.
    fn level(x: &[[f32; 2]]) -> f64 {
        let tail = &x[x.len() / 2..];
        let sum: f64 = tail.iter().map(|f| f64::from(f[0]) * f64::from(f[0])).sum();
        (sum / tail.len() as f64).sqrt()
    }

    fn engine() -> Stage4Engine {
        Stage4Engine::new(48_000.0)
    }

    #[test]
    fn a_rack_with_nothing_on_returns_the_input_level_at_any_offset() {
        for offset in [0.0, 10.55] {
            let out = transfer(&mut engine(), &mut engine(), 4, &input(), offset).unwrap();
            let ratio = level(&out) / level(&input());
            assert!((ratio - 1.0).abs() < 0.02, "{offset}: {ratio}");
        }
    }

    #[test]
    fn an_effect_in_the_wet_rack_changes_the_result_and_silence_is_an_error() {
        let plain = transfer(&mut engine(), &mut engine(), 4, &input(), 0.0).unwrap();
        let mut wet = engine();
        wet.fx_chains[4].reverb_mix = 0.8;
        let out = transfer(&mut engine(), &mut wet, 4, &input(), 0.0).unwrap();
        assert!(out
            .iter()
            .zip(&plain)
            .any(|(a, b)| (a[0] - b[0]).abs() > 1e-3));
        let silent = vec![[0.0; 2]; 64];
        assert!(transfer(&mut engine(), &mut engine(), 4, &silent, 0.0).is_err());
    }

    #[test]
    fn every_listed_switch_turns_one_default_off_flag_on() {
        for name in FX_SWITCHES {
            assert_ne!(fx_with(name).unwrap(), FirmwareFx::DEFAULT, "{name}");
        }
        assert_eq!(fx_with("").unwrap(), FirmwareFx::DEFAULT);
        assert!(fx_with("nope").is_err());
    }

    #[test]
    fn one_source_is_one_organ_pair_or_one_other_layer() {
        let with = |mask| {
            let mut p = ProgramDecoded::default();
            p.global.section_enable_i = 0;
            p.global.scene_1_mask = mask;
            single_source(&p)
        };
        assert_eq!(with(0b000_0001), Some(0));
        assert_eq!(with(0b000_0010), Some(1));
        assert_eq!(with(0b000_0011), Some(0));
        assert_eq!(with(0b001_0000), Some(4));
        assert_eq!(with(0b001_0001), None);
        assert_eq!(with(0b011_0000), None);
    }
}
