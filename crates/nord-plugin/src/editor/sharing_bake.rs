//! GROUP / GLOBAL in the plugin: the copies outlive the mode.
//!
//! The engine copies the source layer's settings to the others every block while a mode is on
//! (`Stage4Engine::apply_fx_sharing`), but `sync_to_engine` rewrites every chain from the host
//! parameters first, so when the mode ends each layer would fall back to its own host values and
//! the copies would be lost. The sink therefore writes the source layer's host values into the
//! other layers' host parameters whenever a mode turns on, changes its source or turns off (the
//! last one keeps the edits made while it was on).
//! While a mode is on, [`mirror`] writes every FX edit to the other layers too, so their host values
//! never go stale and a change of source bakes the effective values.
//!
//! Values held by a loaded program (`ParamIndex::shown` is `None`) are not copied: the host does
//! not own them, and writing them would replace the program's values (D218).

use super::write::ParamWriter;
use nord_core::engine::FxSharing;
use std::ops::Range;

/// Chain indices of the Piano and Synth sections.
const PIANO: Range<usize> = 2..4;
const SYNTH: Range<usize> = 4..7;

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

/// Whether `family` is shared by the mode of `unit` (`None`: every family, a GROUP).
fn keeps(unit: Option<&str>, family: &str) -> bool {
    unit.is_none_or(|u| family.contains(u))
}

/// Each mode as (units filter, source, layers it shares to), in the order `bake` walks them.
fn modes(s: &FxSharing) -> [(Option<&'static str>, Option<usize>, Range<usize>); 5] {
    [
        (None, s.piano_group, PIANO),
        (None, s.synth_group, SYNTH),
        (Some("delay"), s.delay_global, 0..7),
        (Some("comp"), s.comp_global, 0..7),
        (Some("rev"), s.reverb_global, 0..7),
    ]
}

/// Writes the copies for every mode that differs between `before` and `after`.
pub fn bake(w: &mut dyn ParamWriter, before: &FxSharing, after: &FxSharing) {
    for ((unit, was, dsts), (_, now, _)) in modes(before).into_iter().zip(modes(after)) {
        if was == now {
            continue;
        }
        // The source that was in force: a mode turning on copies the new source, a change of source
        // or the end of a mode keeps the outgoing one (its host values are the effective ones).
        if let Some(src) = was.or(now) {
            copy(w, src, dsts, &|f| keeps(unit, f));
        }
    }
}

/// Keeps the host values of a mode's layers in step while it is on: an FX value written to a
/// layer the mode covers is written to the others too. The engine shows the source everywhere;
/// without this the other layers' host values go stale, and a later change of source (or the end
/// of the mode) would bake those stale values over the effective ones.
pub fn mirror(w: &mut dyn ParamWriter, sharing: &FxSharing, written: &[(String, f32)]) {
    for (id, v) in written {
        let Some((family, n)) = id.rsplit_once('_') else {
            continue;
        };
        let Ok(n) = n.parse::<usize>() else { continue };
        if excluded(family) || !is_fx_family(family) || n == 0 {
            continue;
        }
        let layer = n - 1;
        for (unit, src, dsts) in modes(sharing) {
            if src.is_none() || !dsts.contains(&layer) || !keeps(unit, family) {
                continue;
            }
            for d in dsts.filter(|&d| d != layer) {
                w.write_id(&format!("{family}_{}", d + 1), *v);
            }
        }
    }
}

fn is_fx_family(family: &str) -> bool {
    ["fx_", "fxx_", "fxy_", "fxz_", "fxsel_"]
        .iter()
        .any(|p| family.starts_with(p))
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

    #[test]
    fn an_edit_while_a_mode_is_on_reaches_the_other_layers_so_a_source_change_keeps_it() {
        // GROUP from layer 5; the owner raises drive on the source (0.4 -> 0.8).
        let mut h = host();
        let on = FxSharing {
            synth_group: Some(4),
            ..FxSharing::default()
        };
        bake(&mut h, &FxSharing::default(), &on);
        h.values.insert("fx_drive_5".into(), 0.8);
        mirror(&mut h, &on, &[("fx_drive_5".into(), 0.8)]);
        assert_eq!(h.values["fx_drive_6"], 0.8);
        assert_eq!(h.values["fx_drive_7"], 0.8);
        assert!(
            !h.values.contains_key("fx_drive_3"),
            "Piano is another section"
        );
        // An edit on layer 6 moves the source to 6: baking from it keeps drive at 0.8.
        h.values.insert("fx_delay_mix_6".into(), 0.2);
        mirror(&mut h, &on, &[("fx_delay_mix_6".into(), 0.2)]);
        let moved = FxSharing {
            synth_group: Some(5),
            ..FxSharing::default()
        };
        bake(&mut h, &on, &moved);
        assert_eq!(
            h.values["fx_drive_5"], 0.8,
            "stale drive overwrote the edit"
        );
        assert_eq!(h.values["fx_delay_mix_5"], 0.2);
    }

    #[test]
    fn mirror_ignores_flags_rack_power_and_layers_outside_a_mode() {
        let mut h = host();
        let on = FxSharing {
            delay_global: Some(4),
            ..FxSharing::default()
        };
        mirror(
            &mut h,
            &on,
            &[
                ("fx_drive_3".into(), 0.5),
                ("fxx_rack_on_3".into(), 0.0),
                ("fxy_glob_delay_3".into(), 1.0),
                ("fx_delay_mix_3".into(), 0.3),
            ],
        );
        let got = ids(&h);
        assert!(
            got.iter().all(|i| i.starts_with("fx_delay_mix_")),
            "{got:?}"
        );
        assert_eq!(got.len(), 6);
        mirror(
            &mut h,
            &FxSharing::default(),
            &[("fx_delay_mix_3".into(), 0.1)],
        );
        assert_eq!(h.written.len(), 6, "no mode, no copies");
    }

    #[test]
    fn a_change_of_source_copies_the_outgoing_source_not_the_new_one() {
        let mut h = host();
        h.values.insert("fx_drive_6".into(), 0.1); // layer 6 is stale
        let from = FxSharing {
            synth_group: Some(4),
            ..FxSharing::default()
        };
        let to = FxSharing {
            synth_group: Some(5),
            ..FxSharing::default()
        };
        h.values.insert("fx_drive_5".into(), 0.8); // automated while the mode was on
        bake(&mut h, &from, &to);
        assert_eq!(h.values["fx_drive_6"], 0.8);
        assert_eq!(
            h.values["fx_drive_5"], 0.8,
            "the stale value overwrote the source"
        );
    }
}
