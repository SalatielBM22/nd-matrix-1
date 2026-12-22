//! The FX rate-match switch of the shared firmware options (`--fx-rate-match`, D137).
//!
//! The firmware Amp drive and cabinet are per-frame stages of the 43,402 Hz DSP frame rate; at the
//! host rate their response is stretched in frequency (`docs/research/brightness-downstream-oracle.md`).
//! `on` runs them behind `LayerFxChain::set_fx_rate_match`. Default on since D176 (owner approval of
//! 2026-11-21); `--legacy-fx-rate` turns it off. Host rates the converter does not support
//! (`RateMatch::supports`) stay on the per-host-frame path.

use crate::engine::Stage4Engine;

/// Switches the rate match on or off on all seven FX chains. Allocation free once the engine is
/// built (D481), so a firmware preset change may apply it on the audio thread.
pub fn apply_fx_rate_match(engine: &mut Stage4Engine, on: bool) {
    for c in engine.fx_chains.iter_mut() {
        if c.fx_rate_match() != on {
            c.set_fx_rate_match(on);
        }
    }
}

/// Switches the idle skip on or off on all seven FX chains (D161). Plain field writes, so it is
/// safe between audio blocks; a changed state restarts each rack's quiet count.
pub fn apply_fx_idle_skip(engine: &mut Stage4Engine, on: bool) {
    for c in engine.fx_chains.iter_mut() {
        if c.idle_skip() != on {
            c.set_idle_skip(on);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::render_opts::FirmwareOptions;

    #[test]
    fn idle_skip_flag_is_opt_in_parses_describes_and_applies_exactly() {
        assert!(!FirmwareOptions::default().fx_idle_skip);
        assert!(!FirmwareOptions::firmware_all().fx_idle_skip);
        assert!(!FirmwareOptions::legacy_all().fx_idle_skip);
        let o = FirmwareOptions::from_args(&["--fx-idle-skip".to_string()]).unwrap();
        assert!(o.fx_idle_skip && o.summary().contains("fx-idle-skip"));
        let mut e = Stage4Engine::new(48_000.0);
        o.apply_to(&mut e);
        assert!(e.fx_chains.iter().all(|c| c.idle_skip()));
        FirmwareOptions::default().apply_exact(&mut e);
        assert!(e.fx_chains.iter().all(|c| !c.idle_skip()));
    }

    #[test]
    fn compressor_row_is_the_default_and_unit_calls_are_opt_in() {
        let d = FirmwareOptions::default();
        assert!(
            d.fx.compressor_row && !d.fx.mod1_unit_calls,
            "D187 on, D186 opt-in"
        );
        assert!(!d.summary().contains("legacy-compressor-row"));
        assert!(FirmwareOptions::firmware_all().fx.compressor_row);
        let legacy = FirmwareOptions::from_args(&args(&["--legacy-compressor-row"])).unwrap();
        assert!(!legacy.fx.compressor_row);
        assert!(legacy.summary().contains("legacy-compressor-row"));
        let o = FirmwareOptions::from_args(&args(&["--mod1-unit-calls"])).unwrap();
        assert!(o.summary().contains("mod1-unit-calls"));
        let mut e = Stage4Engine::new(48_000.0);
        assert!(e.fx_chains.iter().all(|c| c.firmware_fx.compressor_row));
        o.apply_to(&mut e);
        assert!(e
            .fx_chains
            .iter()
            .all(|c| c.firmware_fx.compressor_row && c.firmware_fx.mod1_unit_calls));
        legacy.apply_to(&mut e);
        assert!(e.fx_chains.iter().all(|c| !c.firmware_fx.compressor_row));
        FirmwareOptions::default().apply_exact(&mut e);
        assert!(e
            .fx_chains
            .iter()
            .all(|c| c.firmware_fx.compressor_row && !c.firmware_fx.mod1_unit_calls));
    }

    fn args(a: &[&str]) -> Vec<String> {
        a.iter().map(|s| (*s).to_string()).collect()
    }

    #[test]
    fn switch_reaches_every_fx_chain_and_is_idempotent() {
        let mut e = Stage4Engine::new(48_000.0);
        assert!(e.fx_chains.iter().all(|c| c.fx_rate_match()), "default on");
        apply_fx_rate_match(&mut e, false);
        apply_fx_rate_match(&mut e, false);
        assert!(e.fx_chains.iter().all(|c| !c.fx_rate_match()));
        apply_fx_rate_match(&mut e, true);
        apply_fx_rate_match(&mut e, true);
        assert!(e.fx_chains.iter().all(|c| c.fx_rate_match()));
    }

    #[test]
    fn unsupported_host_rates_stay_on_the_host_frame_path() {
        let mut e = Stage4Engine::new(400_000.0);
        assert!(e.fx_chains.iter().all(|c| !c.fx_rate_match()));
        apply_fx_rate_match(&mut e, true);
        assert!(e.fx_chains.iter().all(|c| !c.fx_rate_match()));
        // A host below the matcher's range runs its chains at 48 kHz behind the converter (D329).
        let e = Stage4Engine::new(22_050.0);
        assert!(e.fx_chains.iter().all(|c| c.fx_rate_match()));
    }

    fn from_args_no_env(a: &[String]) -> Result<FirmwareOptions, String> {
        FirmwareOptions::from_args_with_env(a, None)
    }

    #[test]
    fn flag_is_default_on_and_legacy_fx_rate_opts_out_through_apply_exact() {
        assert!(FirmwareOptions::default().fx_rate_match);
        assert!(FirmwareOptions::firmware_all().fx_rate_match);
        assert!(!FirmwareOptions::legacy_all().fx_rate_match);
        let d = FirmwareOptions::default();
        assert!(!d.summary().contains("rate"), "{}", d.summary());
        // `--fx-rate-match` stays accepted and is a no-op on the default.
        let o = from_args_no_env(&args(&["--fx-rate-match"])).unwrap();
        assert_eq!(o, d);
        let l = from_args_no_env(&args(&["--legacy-fx-rate"])).unwrap();
        assert!(!l.fx_rate_match && l.summary().contains("legacy-fx-rate"));
        // The opt-out wins over the old opt-in flag.
        let w = from_args_no_env(&args(&["--fx-rate-match", "--legacy-fx-rate"])).unwrap();
        assert!(!w.fx_rate_match);
        let mut e = Stage4Engine::new(48_000.0);
        l.apply_to(&mut e);
        assert!(e.fx_chains.iter().all(|c| !c.fx_rate_match()));
        d.apply_exact(&mut e);
        assert!(e.fx_chains.iter().all(|c| c.fx_rate_match()));
        l.apply_exact(&mut e);
        assert!(e.fx_chains.iter().all(|c| !c.fx_rate_match()));
    }

    #[test]
    fn lp24_is_default_on_and_legacy_lp24_opts_out_through_apply_to() {
        let d = FirmwareOptions::default();
        assert!(d.fx.lp24 && FirmwareOptions::firmware_all().fx.lp24);
        assert!(!FirmwareOptions::legacy_all().fx.lp24);
        assert!(!d.summary().contains("lp24"), "{}", d.summary());
        let mut e = Stage4Engine::new(48_000.0);
        d.apply_to(&mut e);
        assert!(e.fx_chains.iter().all(|c| c.firmware_fx.lp24));
        let l = FirmwareOptions::from_args(&args(&["--legacy-lp24"])).unwrap();
        assert!(!l.fx.lp24 && l.fx.eq && l.summary().contains("legacy-lp24"));
        l.apply_to(&mut e);
        assert!(e
            .fx_chains
            .iter()
            .all(|c| !c.firmware_fx.lp24 && c.firmware_fx.eq));
        // `--legacy-fx-ports` restores the engine pair too, and names itself only.
        let p = FirmwareOptions::from_args(&args(&["--legacy-fx-ports"])).unwrap();
        assert!(!p.fx.lp24 && !p.summary().contains("legacy-lp24"));
    }
}
