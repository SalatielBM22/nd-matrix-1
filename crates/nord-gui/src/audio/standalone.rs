//! The engine the standalone runs, built identically for the audio callback and for the control
//! thread's shadow so both start from the same state (TD-12).

use nord_core::engine::Stage4Engine;
use nord_core::render_opts::FirmwareOptions;
use nord_core::synth::VaWaveform;

/// New engine with the panel's start-up state: Organ A and Piano A sounding, Synth A muted until
/// enabled, SuperSaw on the synth.
pub fn standalone_engine(sample_rate: f32) -> Stage4Engine {
    let mut engine = Stage4Engine::new(sample_rate);
    engine.layer_levels[0].base = 0.85_f32;
    engine.layer_levels[1].base = 0.0_f32;
    engine.layer_levels[2].base = 0.90_f32;
    for level in &mut engine.layer_levels[3..] {
        level.base = 0.0_f32;
    }
    engine.synth_a.waveform = VaWaveform::SuperSaw;
    // Firmware FX stage boxes are made here, not on the audio thread (TD-18).
    engine.reserve_audio_stages();
    // and the file backed organ tables are read here, not on the audio thread (D1158)
    engine.preload_default_organ_tables();
    engine
}

/// The standalone's command line options. `--legacy-all` leaves the file backed organ tables unset
/// ("leave the engine alone"), but [`standalone_engine`] has them installed (D1158), so it says off.
pub fn standalone_options(args: &[String]) -> Result<FirmwareOptions, String> {
    let mut options = FirmwareOptions::from_args(args)?;
    if args.iter().any(|a| a == "--legacy-all") {
        options.b3_wheel_law.get_or_insert(false);
        options.b3_key_weights.get_or_insert(false);
    }
    Ok(options)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_up_levels_match_the_panel_defaults() {
        let e = standalone_engine(48_000.0);
        let base: Vec<f32> = e.layer_levels.iter().map(|l| l.base).collect();
        assert_eq!(
            base,
            [0.85_f32, 0.0_f32, 0.90_f32, 0.0_f32, 0.0_f32, 0.0_f32, 0.0_f32]
        );
        assert_eq!(e.synth_a.waveform, VaWaveform::SuperSaw);
    }

    #[test]
    fn the_default_organ_tables_are_installed_before_the_audio_thread_gets_the_engine() {
        // Without `NS4_WAVE_TABLES` both sides are false.
        let taper = matches!(nord_core::organ::b3_key_weights_status(), Ok(true));
        let e = standalone_engine(48_000.0);
        assert_eq!(e.organ_a.b3_key_weights_loaded(), taper);
        assert_eq!(e.organ_b.b3_key_weights_loaded(), taper);
    }

    #[test]
    fn legacy_all_takes_the_preloaded_organ_tables_out_again() {
        let args = ["nd-matrix-1", "--legacy-all"].map(String::from);
        let options = standalone_options(&args).unwrap();
        assert_eq!(options.b3_wheel_law, Some(false));
        assert_eq!(options.b3_key_weights, Some(false));
        let mut e = standalone_engine(48_000.0);
        options.apply_exact(&mut e);
        for organ in [&e.organ_a, &e.organ_b] {
            assert!(!organ.b3_wheel_law_loaded() && !organ.b3_key_weights_loaded());
        }
    }
}
