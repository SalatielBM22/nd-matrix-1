//! Per-port access to [`FirmwareFx`]: names, CLI list parsing and merging, shared by
//! `--firmware-fx-ports`, the GUI port checkboxes and the options summary.

use super::FirmwareFx;

/// Names of the optional ports in summary / CLI order. `amp` is not listed: it has its own
/// `--amp-path` switch.
pub const PORT_NAMES: [&str; 8] = [
    "delay-laws",
    "delay-time",
    "reverb-mix",
    "reverb",
    "compressor",
    "mod1",
    "mod2",
    "eq",
];

impl FirmwareFx {
    /// Mutable access to a port by its [`PORT_NAMES`] entry.
    pub fn port_mut(&mut self, name: &str) -> Option<&mut bool> {
        Some(match name {
            "delay-laws" => &mut self.delay_laws,
            "delay-time" => &mut self.delay_time,
            "reverb-mix" => &mut self.reverb_mix,
            "reverb" => &mut self.reverb,
            "compressor" => &mut self.compressor,
            "mod1" => &mut self.mod1,
            "mod2" => &mut self.mod2,
            "eq" => &mut self.eq,
            "lp24" => &mut self.lp24,
            _ => return None,
        })
    }

    /// State of a port by name (`false` for an unknown name).
    pub fn port(&self, name: &str) -> bool {
        let mut c = *self;
        c.port_mut(name).is_some_and(|p| *p)
    }

    /// Names of the optional ports that are on, in [`PORT_NAMES`] order.
    pub fn ports_on(&self) -> Vec<&'static str> {
        PORT_NAMES.into_iter().filter(|n| self.port(n)).collect()
    }

    /// Switches on every port that is on in `other` (including `amp`); never switches one off.
    pub fn merge_on(&mut self, other: &FirmwareFx) {
        self.amp |= other.amp;
        self.pump |= other.pump;
        self.lp24 |= other.lp24;
        self.compressor_row |= other.compressor_row;
        self.mod1_unit_calls |= other.mod1_unit_calls;
        self.eq_unit_calls |= other.eq_unit_calls;
        self.eq_word_laws |= other.eq_word_laws;
        self.compressor_first |= other.compressor_first;
        self.mod_fx_laws |= other.mod_fx_laws;
        self.pump_clock_law |= other.pump_clock_law;
        self.compressor_response |= other.compressor_response;
        self.chorus_ext40 |= other.chorus_ext40;
        self.delay_fb_filter |= other.delay_fb_filter;
        self.delay_line |= other.delay_line;
        self.delay_fb_space |= other.delay_fb_space;
        self.delay_fb_vibe |= other.delay_fb_vibe;
        self.delay_fb_flam |= other.delay_fb_flam;
        self.delay_fb_unit_rate |= other.delay_fb_unit_rate;
        self.delay_analog_fw |= other.delay_analog_fw;
        self.delay_ping_pong |= other.delay_ping_pong;
        self.delay_swing |= other.delay_swing;
        self.to_rotary_no_drive |= other.to_rotary_no_drive;
        self.clean_drive |= other.clean_drive;
        self.spring_color |= other.spring_color;
        self.eq_comp_rate |= other.eq_comp_rate;
        self.mod1_clock |= other.mod1_clock;
        self.mod_call_rate |= other.mod_call_rate;
        self.delay_fb_chorus |= other.delay_fb_chorus;
        self.reverb_sharc_bounds |= other.reverb_sharc_bounds;
        self.synth_cab |= other.synth_cab;
        self.mod1_rate_morph |= other.mod1_rate_morph;
        for n in PORT_NAMES {
            if other.port(n) {
                if let Some(p) = self.port_mut(n) {
                    *p = true;
                }
            }
        }
    }

    /// Parses a `--firmware-fx-ports` list (`reverb,mod1,eq`; `all` = every port, `parity` = every
    /// port but the reverb ones, [`FirmwareFx::PARITY`]) and switches
    /// those ports on.
    pub fn enable_ports(&mut self, list: &str) -> Result<(), String> {
        for item in list.split(',').map(str::trim).filter(|s| !s.is_empty()) {
            if item == "all" {
                self.merge_on(&FirmwareFx::ALL);
            } else if item == "parity" {
                self.merge_on(&FirmwareFx::PARITY);
            } else if let Some(p) = self.port_mut(item) {
                *p = true;
            } else {
                return Err(format!(
                    "invalid --firmware-fx-ports entry '{item}' (expected all|parity|lp24|{})",
                    PORT_NAMES.join("|")
                ));
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_listed_port_has_a_distinct_field_and_all_is_complete() {
        let mut f = FirmwareFx::OFF;
        for n in PORT_NAMES {
            assert!(!f.port(n), "{n} starts off");
            *f.port_mut(n).unwrap() = true;
            assert!(f.port(n));
        }
        let all = FirmwareFx::ALL;
        assert!(f.ports_on().len() == PORT_NAMES.len() && PORT_NAMES.iter().all(|n| all.port(n)));
        assert!(f.port_mut("bogus").is_none() && !f.port("bogus"));
    }

    #[test]
    fn list_parsing_merges_and_rejects_unknown() {
        let mut f = FirmwareFx::LEGACY;
        f.enable_ports("reverb, mod2").unwrap();
        assert_eq!(f.ports_on(), ["reverb", "mod2"]);
        assert!(f.amp, "amp untouched");
        f.enable_ports("all").unwrap();
        assert_eq!(f, FirmwareFx::ALL);
        let mut p = FirmwareFx::OFF;
        p.enable_ports("parity").unwrap();
        assert_eq!(p.ports_on().len(), 6);
        assert!(p.amp && !p.reverb && !p.reverb_mix && p.mod2 && p.eq);
        let mut off = FirmwareFx::OFF;
        assert!(off.enable_ports("nope").is_err());
        let mut g = FirmwareFx::OFF;
        g.merge_on(&FirmwareFx::DEFAULT);
        assert!(
            g.amp && g.pump && g.ports_on().len() == 8 && g.reverb,
            "the default is ALL since D410 (PARITY from D173, PUMP D134)"
        );
        let mut pre = FirmwareFx::OFF;
        pre.merge_on(&FirmwareFx::PRE_PARITY);
        assert!(
            pre.amp && pre.pump && pre.ports_on() == ["mod2"],
            "amp, PUMP and Mod 2 (D163, D134)"
        );
        let mut l = FirmwareFx::OFF;
        l.merge_on(&FirmwareFx::LEGACY);
        assert!(l.amp && l.pump && l.ports_on().is_empty());
    }
}
