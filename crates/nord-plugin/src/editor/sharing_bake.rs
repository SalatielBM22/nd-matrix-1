//! GROUP / GLOBAL in the plugin: the copies outlive the mode.
//!
//! The engine copies the source layer's settings to the others every block while a mode is on
//! (`Stage4Engine::apply_fx_sharing`), but `sync_to_engine` rewrites every chain from the host
//! parameters first, so when the mode ends each layer would fall back to its own host values and
//! the copies would be lost. The sink therefore writes the source layer's host values into the
//! other layers' host parameters whenever a mode turns on, changes its source or turns off (the
//! last one keeps the edits made while it was on).
//!
//! Values held by a loaded program (`ParamIndex::shown` is `None`) are not copied: the host does
//! not own them, and writing them would replace the program's values (D218).

use super::write::ParamWriter;
use nord_core::engine::FxSharing;
use std::ops::Range;

/// Chain indices of the Piano and Synth sections.
const PIANO: Range<usize> = 2..4;
const SYNTH: Range<usize> = 4..7;

/// One sharing mode: source before, source after, layers it shares to, families it copies.
type Mode<'a> = (
    Option<usize>,
    Option<usize>,
    Range<usize>,
    &'a dyn Fn(&str) -> bool,
);

/// Families that are never copied: the mode flags themselves and the per-layer rack power.
fn excluded(family: &str) -> bool {
    family.starts_with("fxy_glob_") || family == "fxy_group" || family == "fxx_rack_on"
}

fn flag(w: &dyn ParamWriter, family: &str, layer: usize) -> bool {
    w.current(&format!("{family}_{}", layer + 1))
        .is_some_and(|v| v >= 0.5)
}

/// The sharing modes the host parameters hold now (lowest layer wins, as `sync_to_engine`).
pub fn read_sharing(w: &dyn ParamWriter) -> FxSharing {
    let first = |family: &str, range: Range<usize>| range.into_iter().find(|&i| flag(w, family, i));
    FxSharing {
        delay_global: first("fxy_glob_delay", 0..7),
        comp_global: first("fxy_glob_comp", 0..7),
        reverb_global: first("fxy_glob_rev", 0..7),
        piano_group: first("fxy_group", PIANO),
        synth_group: first("fxy_group", SYNTH),
    }
}

/// Copies `src` to `dsts` for the families `keep` accepts.
fn copy(w: &mut dyn ParamWriter, src: usize, dsts: Range<usize>, keep: &dyn Fn(&str) -> bool) {
    for family in w.layer_families(src as u8 + 1) {
        if excluded(&family) || !keep(&family) {
            continue;
        }
        let Some(v) = w.current(&format!("{family}_{}", src + 1)) else {
            continue;
        };
        for d in dsts.clone().filter(|&d| d != src) {
            w.write_id(&format!("{family}_{}", d + 1), v);
        }
    }
}

/// Writes the copies for every mode that differs between `before` and `after`.
pub fn bake(w: &mut dyn ParamWriter, before: &FxSharing, after: &FxSharing) {
    let unit = |name: &'static str| move |f: &str| f.contains(name);
    let all = |_: &str| true;
    let modes: [Mode; 5] = [
        (before.piano_group, after.piano_group, PIANO, &all),
        (before.synth_group, after.synth_group, SYNTH, &all),
        (
            before.delay_global,
            after.delay_global,
            0..7,
            &unit("delay"),
        ),
        (before.comp_global, after.comp_global, 0..7, &unit("comp")),
        (
            before.reverb_global,
            after.reverb_global,
            0..7,
            &unit("rev"),
        ),
    ];
    for (was, now, dsts, keep) in modes {
        if was == now {
            continue;
        }
        if let Some(src) = now.or(was) {
            copy(w, src, dsts, keep);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeMap;

    /// Host values by id; `layer_families` lists the `fx*` ids of a layer.
    #[derive(Default)]
    struct Host {
        values: BTreeMap<String, f32>,
        written: Vec<(String, f32)>,
    }

    impl Host {
        fn layer(mut self, n: u8, family: &str, v: f32) -> Self {
            self.values.insert(format!("{family}_{n}"), v);
            self
        }
    }

    impl ParamWriter for Host {
        fn write(&mut self, _w: &crate::editor::write::ParamWrite) -> bool {
            false
        }
        fn current(&self, id: &str) -> Option<f32> {
            self.values.get(id).copied()
        }
        fn layer_families(&self, n: u8) -> Vec<String> {
            let suffix = format!("_{n}");
            self.values
                .keys()
                .filter_map(|k| k.strip_suffix(suffix.as_str()))
                .map(str::to_string)
                .collect()
        }
        fn write_id(&mut self, id: &str, plain: f32) -> bool {
            self.written.push((id.to_string(), plain));
            self.values.insert(id.to_string(), plain);
            true
        }
    }

    fn host() -> Host {
        Host::default()
            .layer(5, "fx_delay_mix", 0.9)
            .layer(5, "fx_drive", 0.4)
            .layer(5, "fx_rev_mix", 0.7)
            .layer(5, "fxx_rack_on", 0.0)
            .layer(5, "fxy_group", 1.0)
            .layer(5, "fxy_glob_delay", 1.0)
    }

    fn ids(h: &Host) -> Vec<&str> {
        h.written.iter().map(|(k, _)| k.as_str()).collect()
    }

    #[test]
    fn a_group_copies_the_source_to_its_section_only_and_skips_flags_and_rack_power() {
        let mut h = host();
        let on = FxSharing {
            synth_group: Some(4),
            ..FxSharing::default()
        };
        bake(&mut h, &FxSharing::default(), &on);
        let got = ids(&h);
        assert!(got.contains(&"fx_delay_mix_6") && got.contains(&"fx_delay_mix_7"));
        assert!(got.contains(&"fx_drive_6") && got.contains(&"fx_rev_mix_7"));
        assert!(
            !got.iter().any(|i| i.ends_with("_5") || i.ends_with("_1")),
            "{got:?}"
        );
        assert!(!got
            .iter()
            .any(|i| i.starts_with("fxy_") || i.starts_with("fxx_rack_on")));
        assert_eq!(h.values["fx_delay_mix_7"], 0.9);
    }

    #[test]
    fn leaving_a_mode_copies_the_source_again_so_its_last_edits_stay() {
        let mut h = host();
        let on = FxSharing {
            synth_group: Some(4),
            ..FxSharing::default()
        };
        bake(&mut h, &FxSharing::default(), &on);
        h.written.clear();
        h.values.insert("fx_drive_5".into(), 0.8); // edited while the mode was on
        bake(&mut h, &on, &FxSharing::default());
        assert_eq!(h.values["fx_drive_6"], 0.8);
        assert_eq!(h.values["fx_drive_7"], 0.8);
    }

    #[test]
    fn a_global_unit_copies_only_that_unit_to_every_layer() {
        let mut h = host();
        let on = FxSharing {
            delay_global: Some(4),
            ..FxSharing::default()
        };
        bake(&mut h, &FxSharing::default(), &on);
        let got = ids(&h);
        assert!(got.contains(&"fx_delay_mix_1") && got.contains(&"fx_delay_mix_7"));
        assert!(!got
            .iter()
            .any(|i| i.starts_with("fx_drive") || i.starts_with("fx_rev")));
    }

    #[test]
    fn an_unchanged_mode_writes_nothing_and_flags_are_read_back() {
        let mut h = host();
        let s = read_sharing(&h);
        assert_eq!((s.synth_group, s.delay_global), (Some(4), Some(4)));
        bake(&mut h, &s, &s);
        assert!(h.written.is_empty());
    }

    #[test]
    fn values_the_host_does_not_own_are_not_copied() {
        let mut h = host();
        h.values.remove("fx_drive_5"); // `current` is None: a loaded program owns it
        let on = FxSharing {
            synth_group: Some(4),
            ..FxSharing::default()
        };
        bake(&mut h, &FxSharing::default(), &on);
        assert!(!ids(&h).iter().any(|i| i.starts_with("fx_drive")));
    }

    /// The real parameter ids: the family names the copy filters rely on exist and are copied.
    struct Real<'a> {
        index: &'a crate::editor::index::ParamIndex,
        written: Vec<(String, f32)>,
    }

    impl ParamWriter for Real<'_> {
        fn write(&mut self, _w: &crate::editor::write::ParamWrite) -> bool {
            false
        }
        fn current(&self, id: &str) -> Option<f32> {
            self.index.shown(id)
        }
        fn layer_families(&self, n: u8) -> Vec<String> {
            self.index.fx_families_of_layer(n)
        }
        fn write_id(&mut self, id: &str, plain: f32) -> bool {
            self.written.push((id.to_string(), plain));
            true
        }
    }

    #[test]
    fn the_real_parameter_families_are_copied_and_the_flags_are_not() {
        use nih_plug::prelude::{FloatParam, FloatRange};
        let mut p = crate::params::Stage4Params::default();
        p.layer_fx.layers[4].delay_mix =
            FloatParam::new("t", 0.9, FloatRange::Linear { min: 0.0, max: 1.0 });
        let index = crate::editor::index::ParamIndex::new(&p);
        let mut h = Real {
            index: &index,
            written: Vec::new(),
        };
        assert_eq!(read_sharing(&h), FxSharing::default());
        let on = FxSharing {
            synth_group: Some(4),
            ..FxSharing::default()
        };
        bake(&mut h, &FxSharing::default(), &on);
        let get = |id: &str| h.written.iter().find(|(k, _)| k == id).map(|(_, v)| *v);
        assert_eq!(get("fx_delay_mix_6"), Some(0.9));
        assert_eq!(get("fx_delay_mix_7"), Some(0.9));
        assert!(get("fx_delay_mix_3").is_none(), "Piano is another section");
        for flag in [
            "fxy_group_6",
            "fxy_glob_delay_6",
            "fxx_rack_on_6",
            "fxy_glob_rev_6",
        ] {
            assert!(get(flag).is_none(), "{flag} must not be copied");
        }
        assert!(h.written.len() > 20, "only {} writes", h.written.len());
    }
}
