//! The delay feedback filter of the shared firmware options. It is on in the engine default
//! (D1152; opt-in D485), so it has the `--legacy-delay-fb-filter` opt-out; the old opt-in spelling
//! `--fx-delay-fb-filter` stays accepted.

use crate::fx::FirmwareFx;
use crate::render_opts::FirmwareOptions;

/// ASSUMED: the flag spellings are project-defined (no hardware counterpart); the parse and
/// summary tests below pin them.
const OPT_IN: &str = "--fx-delay-fb-filter";
/// ASSUMED: project-defined like `OPT_IN`, pinned by the same tests.
const OPT_OUT: &str = "--legacy-delay-fb-filter";

impl FirmwareOptions {
    /// Applies the opt-in spelling, then the opt-out (which wins). Public so `program_sweep` can
    /// apply them to both of its modes.
    pub fn apply_delay_args(&mut self, args: &[String]) {
        let has = |name: &str| args.iter().any(|a| a == name);
        self.fx.delay_fb_filter |= has(OPT_IN);
        if has(OPT_OUT) {
            self.fx.delay_fb_filter = false;
        }
    }
}

/// Writes the switch of `opts` to a chain, off included (`merge_on` only switches on).
pub(crate) fn write(opts: &FirmwareFx, chain: &mut FirmwareFx) {
    chain.delay_fb_filter = opts.delay_fb_filter;
}

/// Names the switch where it differs from what `parts` implies: `legacy-fx-ports` alone means off,
/// anything else (`legacy-mod2` too, which keeps the filter) means on.
pub(crate) fn summarize(opts: &FirmwareFx, parts: &mut Vec<String>) {
    let implied = !parts.iter().any(|p| p == "legacy-fx-ports");
    if opts.delay_fb_filter != implied {
        let name = if opts.delay_fb_filter {
            OPT_IN
        } else {
            OPT_OUT
        };
        parts.push(name.trim_start_matches("--").into());
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::engine::Stage4Engine;

    fn parse(a: &[&str]) -> FirmwareOptions {
        let a: Vec<String> = a.iter().map(|s| (*s).to_string()).collect();
        FirmwareOptions::from_args_with_env(&a, None).unwrap()
    }

    fn all_chains(e: &Stage4Engine, on: bool) -> bool {
        e.fx_chains
            .iter()
            .all(|c| c.firmware_fx.delay_fb_filter == on)
    }

    #[test]
    fn on_in_the_default_parity_and_a_new_engine_and_off_in_the_older_sets() {
        for set in [FirmwareFx::DEFAULT, FirmwareFx::PARITY, FirmwareFx::ALL] {
            assert!(set.delay_fb_filter);
        }
        for set in [FirmwareFx::OFF, FirmwareFx::LEGACY, FirmwareFx::PRE_PARITY] {
            assert!(!set.delay_fb_filter);
        }
        assert!(all_chains(&Stage4Engine::new(48_000.0), true));
        assert_eq!(parse(&[]).summary(), "defaults");
        assert!(!FirmwareOptions::legacy_all().fx.delay_fb_filter);
    }

    #[test]
    fn the_opt_out_switches_every_chain_off_and_names_itself() {
        let o = parse(&[OPT_OUT]);
        assert!(!o.fx.delay_fb_filter);
        assert!(
            o.summary().contains("legacy-delay-fb-filter"),
            "{}",
            o.summary()
        );
        // the opt-out also wins over the firmware preset
        assert!(!parse(&["--firmware-all", OPT_OUT]).fx.delay_fb_filter);

        let mut e = Stage4Engine::new(48_000.0);
        o.apply_to(&mut e);
        assert!(all_chains(&e, false));
        parse(&[]).apply_to(&mut e);
        assert!(all_chains(&e, true));
    }

    #[test]
    fn the_summary_names_the_filter_relative_to_the_preset() {
        // `--legacy-mod2` keeps the filter, so its opt-out must still be named
        let o = parse(&["--legacy-mod2", OPT_OUT]);
        assert!(
            o.summary().contains("legacy-delay-fb-filter"),
            "{}",
            o.summary()
        );
        let o = parse(&["--legacy-mod2"]);
        assert!(
            o.fx.delay_fb_filter && !o.summary().contains("delay-fb"),
            "{}",
            o.summary()
        );
        // `--legacy-fx-ports` drops it, so asking for it back must show
        let o = parse(&["--legacy-fx-ports", OPT_IN]);
        assert!(
            o.summary().contains("fx-delay-fb-filter"),
            "{}",
            o.summary()
        );
        // `--legacy-all` reads as `legacy-mod2`, so the filter it drops is named
        let o = FirmwareOptions::legacy_all();
        assert!(
            o.summary().contains("legacy-delay-fb-filter"),
            "{}",
            o.summary()
        );
    }

    #[test]
    fn the_old_opt_in_spelling_stays_accepted_and_the_preset_opt_out_names_only_itself() {
        assert!(parse(&["--legacy-all", OPT_IN]).fx.delay_fb_filter);
        let p = parse(&["--legacy-fx-ports"]);
        assert!(!p.fx.delay_fb_filter);
        assert!(!p.summary().contains("legacy-delay"), "{}", p.summary());
    }
}
