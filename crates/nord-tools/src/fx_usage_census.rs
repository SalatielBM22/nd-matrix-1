//! Census of the FX units and types the factory programs use (`fx_usage_census` binary,
//! `docs/research/fx-native-census.md`).
//!
//! One row per feature (`mod1:RM`, `amp:LP24`, `delay-fx:ENS`, ...): in how many programs at least
//! one layer that is on uses it, and on how many layer chains. The FX block is the one the program
//! load applies (`Stage4Engine::apply_fx_chain`); the organ layers share one block. Numbers only:
//! no program, firmware or sample content (D20, D128).

use nord_core::cbin::{FxDecoded, ProgramDecoded};
use std::collections::{BTreeMap, BTreeSet};

const MOD1: [&str; 6] = ["A-PAN", "TREM", "RM", "A-WAH", "WAH", "PUMP"];
const MOD2: [&str; 6] = ["PHAS", "FLANG", "CHOR", "VIBE", "ENS", "SPIN"];
const REVERB: [&str; 6] = ["SPRING", "BOOTH", "ROOM", "STAGE", "HALL", "CATH"];
const AMP: [&str; 10] = [
    "EQ-only",
    "Twin",
    "Twin-II",
    "JC",
    "JC-II",
    "Small",
    "Small-II",
    "To-Rotary",
    "LP24",
    "HP24",
];
const DELAY_FX: [&str; 5] = ["ENS", "VIBE", "CHOR", "FLAM", "SPACE"];
const DELAY_FILTER: [&str; 4] = ["bypass", "LP", "HP", "BP"];

/// Programs and layer chains per feature.
#[derive(Debug, Default)]
pub struct Census {
    rows: BTreeMap<String, (BTreeSet<usize>, usize)>,
    programs: usize,
}

/// `base name` plus ` var` for the odd value of a firmware type pair.
fn paired(names: &[&str], raw: u8) -> String {
    let name = names.get(usize::from(raw >> 1)).copied().unwrap_or("?");
    if raw & 1 == 1 {
        format!("{name} var")
    } else {
        name.to_string()
    }
}

/// The feature keys one FX block uses.
pub fn features(fx: &FxDecoded) -> Vec<String> {
    let mut out = Vec::new();
    if fx.mod1_enabled {
        let name = paired(&MOD1, fx.mod1_type_raw);
        if fx.mod1_clock_sync {
            out.push(format!("mod1-mstclk:{name}"));
        }
        out.push(format!("mod1:{name}"));
    }
    if fx.mod2_enabled {
        out.push(format!("mod2:{}", paired(&MOD2, fx.mod2_type_raw)));
    }
    if fx.amp_enabled {
        let mode = usize::from(fx.amp_mode());
        let name = AMP.get(mode).copied().unwrap_or("?");
        out.push(format!("amp:{name}"));
        if fx.amp_drive > 0.01 {
            out.push(format!("amp-drive:{name}"));
        }
        for (band, db) in [
            ("bass", fx.eq_bass_db),
            ("mid", fx.eq_mid_db),
            ("treble", fx.eq_treble_db),
        ] {
            // LP24 / HP24 use the Mid knob as resonance, not as a band.
            if db.abs() > 0.1 && !(band == "mid" && matches!(mode, 8 | 9)) {
                out.push(format!("eq:{band}"));
                out.push("eq:any".to_string());
            }
        }
    }
    if fx.comp_enabled {
        out.push("comp:any".to_string());
        if fx.comp_fast {
            out.push("comp:fast".to_string());
        }
    }
    if fx.delay_enabled {
        out.push("delay:any".to_string());
        if fx.delay_analog_on() {
            out.push("delay:analog".to_string());
        }
        if fx.delay_ping_pong_on() {
            out.push("delay:ping-pong".to_string());
        }
        if fx.delay_clock_sync {
            out.push("delay:mstclk".to_string());
        }
        let filter = DELAY_FILTER[usize::from(fx.delay_filter_type() & 3)];
        out.push(format!("delay-filter:{filter}"));
        if fx.delay_fb_fx_type >= 2 {
            let raw = fx.delay_fb_fx_type - 2;
            out.push(format!("delay-fx:{}", paired(&DELAY_FX, raw)));
            out.push("delay-fx:any".to_string());
        }
    }
    if fx.reverb_enabled {
        let name = paired(&REVERB, fx.reverb_type4());
        match fx.reverb_color {
            1 => out.push(format!("reverb-dark:{name}")),
            2 => out.push(format!("reverb-bright:{name}")),
            _ => {}
        }
        out.push(format!("reverb:{name}"));
        out.push("reverb:any".to_string());
    }
    out.sort();
    out.dedup();
    out
}

/// The FX blocks of the layers that are on, with their section name. Organ A and B share one.
pub fn active_blocks(prog: &ProgramDecoded) -> Vec<(&'static str, &FxDecoded)> {
    let mut out = Vec::new();
    if prog.organ.layer_a_enabled || prog.organ.layer_b_enabled {
        out.push(("organ", &prog.organ.fx));
    }
    let (p, s) = (&prog.piano, &prog.synth);
    for (on, fx) in [(p.layer_a.enabled, &p.fx_a), (p.layer_b.enabled, &p.fx_b)] {
        if on {
            out.push(("piano", fx));
        }
    }
    for (on, fx) in [
        (s.layer_a.enabled, &s.fx_a),
        (s.layer_b.enabled, &s.fx_b),
        (s.layer_c.enabled, &s.fx_c),
    ] {
        if on {
            out.push(("synth", fx));
        }
    }
    out
}

impl Census {
    fn count(&mut self, key: String, program: usize) {
        let row = self.rows.entry(key).or_default();
        row.0.insert(program);
        row.1 += 1;
    }

    /// Adds one program.
    pub fn add(&mut self, prog: &ProgramDecoded) {
        let id = self.programs;
        self.programs += 1;
        for (section, fx) in active_blocks(prog) {
            self.count(format!("chains:{section}"), id);
            for key in features(fx) {
                self.count(format!("{key}@{section}"), id);
                self.count(key, id);
            }
        }
        let organ_on = prog.organ.layer_a_enabled || prog.organ.layer_b_enabled;
        if organ_on && prog.organ.rotary_enabled {
            self.count("rotary:organ".to_string(), id);
        }
        if prog.global.master_compressor > 0.01 {
            self.count("master:compressor".to_string(), id);
        }
    }

    /// Number of programs added.
    pub fn programs(&self) -> usize {
        self.programs
    }

    /// `(programs, chains)` of a feature key.
    pub fn get(&self, key: &str) -> (usize, usize) {
        self.rows.get(key).map_or((0, 0), |r| (r.0.len(), r.1))
    }

    /// `feature,programs,chains,organ,piano,synth` (the last three: programs per section).
    pub fn to_csv(&self) -> String {
        let mut text = String::from("feature,programs,chains,organ,piano,synth\n");
        for (key, (programs, chains)) in self.rows.iter().filter(|(k, _)| !k.contains('@')) {
            let by = |s: &str| self.get(&format!("{key}@{s}")).0;
            text.push_str(&format!(
                "{key},{},{chains},{},{},{}\n",
                programs.len(),
                by("organ"),
                by("piano"),
                by("synth")
            ));
        }
        text
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `FxDecoded` has a private field, so no struct update syntax from outside `nord-core`.
    #[allow(clippy::field_reassign_with_default)]
    fn busy() -> FxDecoded {
        let mut fx = FxDecoded::default();
        fx.mod1_enabled = true;
        fx.mod1_type_raw = 5;
        fx.mod2_enabled = true;
        fx.mod2_type_raw = 8;
        fx.amp_enabled = true;
        fx.amp_type_new = 8;
        fx.eq_mid_db = 3.0;
        fx.eq_bass_db = -2.0;
        fx.delay_enabled = true;
        fx.delay_fb_fx_type = 9;
        fx.reverb_enabled = true;
        fx.reverb_type_raw = 0;
        fx.reverb_color = 1;
        fx
    }

    #[test]
    fn features_name_every_unit_of_a_block() {
        let f = features(&busy());
        for want in [
            "mod1:RM var",
            "mod2:ENS",
            "amp:LP24",
            "eq:bass",
            "eq:any",
            "delay:any",
            "delay-filter:bypass",
            "delay-fx:FLAM var",
            "reverb:SPRING",
            "reverb-dark:SPRING",
        ] {
            assert!(f.iter().any(|k| k == want), "missing {want} in {f:?}");
        }
        assert!(
            !f.iter().any(|k| k == "eq:mid"),
            "LP24 Mid is the resonance"
        );
    }

    #[test]
    fn a_disabled_block_uses_nothing() {
        assert!(features(&FxDecoded::default()).is_empty());
    }

    #[test]
    fn a_program_counts_once_however_many_layers_use_a_feature() {
        let mut prog = ProgramDecoded::default();
        prog.organ.layer_a_enabled = false;
        prog.organ.layer_b_enabled = false;
        prog.piano.layer_a.enabled = false;
        prog.piano.layer_b.enabled = false;
        prog.synth.layer_a.enabled = true;
        prog.synth.layer_b.enabled = true;
        prog.synth.layer_c.enabled = false;
        prog.synth.fx_a = busy();
        prog.synth.fx_b = busy();
        prog.synth.fx_c = busy();
        let mut c = Census::default();
        c.add(&prog);
        assert_eq!(c.programs(), 1);
        assert_eq!(c.get("mod2:ENS"), (1, 2), "layer C is off");
        assert_eq!(c.get("chains:synth"), (1, 2));
        assert_eq!(c.get("chains:organ"), (0, 0));
        let csv = c.to_csv();
        assert!(csv.starts_with("feature,programs,chains,organ,piano,synth\n"));
        assert!(csv.contains("\nmod2:ENS,1,2,0,0,1\n"), "{csv}");
    }
}
