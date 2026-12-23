//! The `--fx-synth-cab` switch of the shared firmware options (`FirmwareFx::synth_cab`, opt-in).
//!
//! The synth units' cabinet words are read from the OS update file `NS4_WAVE_TABLES` names (D128),
//! so the flag is refused where no readable file is named, instead of reporting a cabinet that is
//! not running.

use crate::engine::Stage4Engine;
use crate::fx::{fw_synth_cab, DelayUnit};

/// The flag.
pub(crate) const FLAG: &str = "--fx-synth-cab";

/// Checks that the flag can be honoured with `NS4_WAVE_TABLES = env`. Setup time only.
pub(crate) fn check(env: Option<&str>) -> Result<(), String> {
    match fw_synth_cab::load(env) {
        Ok(Some(_)) => Ok(()),
        Ok(None) => Err(format!("{FLAG} needs NS4_WAVE_TABLES (an OS update file)")),
        Err(why) => Err(format!("{FLAG}: {why}")),
    }
}

/// With the switch on, hands the cabinets to the synth chains ([`attach`]).
pub(crate) fn apply(engine: &mut Stage4Engine, on: bool, env: Option<&str>) {
    if on {
        attach(engine, env);
    }
}

/// Reads the cabinets (once per file) and hands them to the three synth chains, where they wait for
/// the switch: a real-time host moves it with `apply_exact` on the audio thread, which reads no file,
/// so `Stage4Engine::reserve_audio_stages` calls this while the engine is built. Setup time only;
/// without a usable file the chains keep the organ and piano cabinet.
pub(crate) fn attach(engine: &mut Stage4Engine, env: Option<&str>) {
    let Ok(Some(cabs)) = fw_synth_cab::load(env) else {
        return;
    };
    for c in engine.fx_chains.iter_mut() {
        if c.delay_unit == DelayUnit::Synth {
            c.set_synth_cabs(cabs);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render_opts::FirmwareOptions;

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn the_flag_is_off_by_default_and_needs_a_usable_update_file() {
        assert!(!FirmwareOptions::default().fx.synth_cab);
        assert!(!FirmwareOptions::firmware_all().fx.synth_cab);
        assert!(!FirmwareOptions::legacy_all().fx.synth_cab);
        let none = FirmwareOptions::from_args_with_env(&args(&[FLAG]), None).unwrap_err();
        assert!(none.contains("NS4_WAVE_TABLES"), "{none}");
        // an unreadable file is an error: from the parser (another loader may report it first) and,
        // from this switch, with its name
        let bad = Some("no/such/update.exe");
        assert!(FirmwareOptions::from_args_with_env(&args(&[FLAG]), bad).is_err());
        assert!(check(bad).unwrap_err().starts_with(FLAG));
    }

    #[test]
    fn applying_without_a_file_leaves_the_engine_as_it_was() {
        let render = |on: bool| {
            let mut e = Stage4Engine::new(48_000.0);
            apply(&mut e, on, None);
            e.synth_a.note_on(60, 100);
            (0..2048).map(|_| e.render_frame()).collect::<Vec<_>>()
        };
        assert_eq!(render(false), render(true));
    }

    /// The standalone and the plugin build the engine, then move the switch with `apply_exact`.
    /// Needs the user's OS update file.
    #[test]
    fn a_reserved_engine_takes_the_switch_from_apply_exact() {
        if std::env::var("NS4_WAVE_TABLES").is_err() {
            return;
        }
        let mut e = Stage4Engine::new(48_000.0);
        e.reserve_audio_stages();
        assert!(e.fx_chains.iter().all(|c| c.synth_cab_taps(1).is_none()));
        let mut o = FirmwareOptions::default();
        o.fx.synth_cab = true;
        o.apply_exact(&mut e);
        for (i, c) in e.fx_chains.iter().enumerate() {
            assert_eq!(c.synth_cab_taps(1).is_some(), i >= 4, "chain {i}");
        }
    }

    /// Needs the user's OS update file, like the other file-gated tests here.
    #[test]
    fn with_an_update_file_the_flag_parses_describes_and_reaches_the_synth_chains() {
        let Ok(path) = std::env::var("NS4_WAVE_TABLES") else {
            return;
        };
        let o = FirmwareOptions::from_args_with_env(&args(&[FLAG]), Some(&path)).unwrap();
        assert!(o.fx.synth_cab && o.summary().contains("fx-synth-cab"));
        let mut e = Stage4Engine::new(48_000.0);
        apply(&mut e, true, Some(&path));
        for (i, c) in e.fx_chains.iter_mut().enumerate() {
            c.firmware_fx.synth_cab = true;
            assert_eq!(c.synth_cab_taps(1).is_some(), i >= 4, "chain {i}");
        }
    }
}
