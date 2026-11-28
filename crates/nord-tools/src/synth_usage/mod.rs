//! Usage histogram of the Synth layer parameters over the factory programs
//! (`synth_usage`, `docs/research/synth-fast-engine-audit.md`).
//!
//! Counts, per parameter value, how many sounding Synth layers and how many programs use it.
//! A layer counts as sounding when the program's exact scene masks (`default_layer_a`, the
//! firmware routing rule of `engine/routing.rs`) have its bit set in scene I or II. The output
//! holds derived counts only: no bank bytes, no per-program dump. Offline tooling.

pub mod combos;
pub mod facts;
pub mod facts_layer;
pub mod gaps;
pub mod raw_bits;
pub mod sample_facts;

use combos::combo_facts;
use facts::layer_facts;
pub use facts::Fact;
use nord_core::cbin::{ProgramDecoded, ProgramSoundRefs};
use nord_core::engine::default_layer_a;
use raw_bits::raw_layer_facts;
use serde_json::{json, Map, Value};
use std::collections::{BTreeMap, BTreeSet};

/// Bit of Synth layer A in a scene mask (`LayerId::SynthA`); B and C follow.
const SYNTH_A_BIT: u8 = 4;

/// Per-value tally: sounding layers using it and the programs they belong to.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Cell {
    pub layers: usize,
    pub programs: BTreeSet<usize>,
}

/// Histogram of every fact over a set of programs.
#[derive(Debug, Default, Clone, PartialEq, Eq)]
pub struct Usage {
    /// Programs offered to [`Usage::add_program`].
    pub programs: usize,
    /// Programs with at least one sounding Synth layer.
    pub synth_programs: usize,
    /// Sounding Synth layers over all programs.
    pub layers: usize,
    /// `parameter -> value -> tally`.
    pub params: BTreeMap<String, BTreeMap<String, Cell>>,
    /// `gap id -> tally` of the layers each gap of `gaps::GAPS` touches.
    pub gaps: BTreeMap<&'static str, Cell>,
}

/// Which Synth layers `A, B, C` sound in scene I or II of `prog`.
pub fn sounding_layers(prog: &ProgramDecoded) -> [bool; 3] {
    let g = &prog.global;
    let m = default_layer_a(g.section_enable_i, g.scene_1_mask)
        | default_layer_a(g.section_enable_ii, g.scene_2_mask);
    std::array::from_fn(|i| m & (1 << (SYNTH_A_BIT + i as u8)) != 0)
}

/// Category folder of a sample entry name `Samp Lib/<category>/<name>.nsmp4`; `?` when the entry
/// has no folder.
pub fn sample_category(entry: &str) -> String {
    let parts: Vec<&str> = entry.split('/').collect();
    if parts.len() >= 3 {
        parts[parts.len() - 2].to_owned()
    } else {
        "?".to_owned()
    }
}

impl Usage {
    fn record(&mut self, program: usize, key: &str, value: &str) {
        let cell = self
            .params
            .entry(key.to_owned())
            .or_default()
            .entry(value.to_owned())
            .or_default();
        cell.layers += 1;
        cell.programs.insert(program);
    }

    fn record_all(&mut self, program: usize, facts: &[Fact]) {
        for (k, v) in facts {
            self.record(program, k, v);
        }
    }

    /// Adds program number `id` (`refs`: its resolved sample entries, `None` skips the sample
    /// facts).
    pub fn add_program(
        &mut self,
        id: usize,
        prog: &ProgramDecoded,
        refs: Option<&ProgramSoundRefs>,
    ) {
        self.add_program_with(id, prog, refs, &mut |_| Vec::new());
    }

    /// Like [`Usage::add_program`]; `sample_facts` turns a sample entry name into the facts of
    /// its `.nsmp4` (`sample_facts.rs`).
    pub fn add_program_with(
        &mut self,
        id: usize,
        prog: &ProgramDecoded,
        refs: Option<&ProgramSoundRefs>,
        sample_facts: &mut dyn FnMut(&str) -> Vec<Fact>,
    ) {
        self.programs += 1;
        let sounding = sounding_layers(prog);
        let count = sounding.iter().filter(|&&s| s).count();
        if count == 0 {
            return;
        }
        self.synth_programs += 1;
        self.record(id, "program.synth_layers_sounding", &count.to_string());
        let syn = &prog.synth;
        let layers = [
            (&syn.layer_a, &syn.fx_a),
            (&syn.layer_b, &syn.fx_b),
            (&syn.layer_c, &syn.fx_c),
        ];
        let packed = syn.pack().ok();
        let sample_refs = refs.map(|r| [&r.synth_a, &r.synth_b, &r.synth_c]);
        for (i, (layer, fx)) in layers.into_iter().enumerate() {
            if !sounding[i] {
                continue;
            }
            self.layers += 1;
            let mut facts = layer_facts(layer, fx);
            facts.extend(combo_facts(layer));
            if let Some(p) = &packed {
                facts.extend(raw_layer_facts(p, i, layer.osc_mode));
            }
            let zone = prog.global.kb_zone[4 + i].to_string();
            facts.push(("layer.kb_zone_code".to_owned(), zone));
            let sustped = if prog.global.synth_sustain[i] {
                "on"
            } else {
                "off"
            };
            facts.push(("layer.sustped".to_owned(), sustped.to_owned()));
            if layer.osc_mode == nord_core::synth::SynthOscMode::Sample {
                let entry = sample_refs.and_then(|r| r[i].as_deref());
                let cat = entry.map_or_else(|| "unresolved".to_owned(), sample_category);
                facts.push(("osc.sample.category".to_owned(), cat));
                if let Some(e) = entry {
                    facts.extend(sample_facts(e));
                }
            }
            self.record_all(id, &facts);
            let l = gaps::Layer::new(&facts);
            for g in gaps::GAPS.iter().filter(|g| (g.test)(&l)) {
                let cell = self.gaps.entry(g.id).or_default();
                cell.layers += 1;
                cell.programs.insert(id);
            }
        }
    }

    /// Tally of `key=value`, `(layers, programs)`; zero when never seen.
    pub fn count(&self, key: &str, value: &str) -> (usize, usize) {
        self.params
            .get(key)
            .and_then(|m| m.get(value))
            .map_or((0, 0), |c| (c.layers, c.programs.len()))
    }

    /// JSON document: totals and `params[key][value] = {layers, programs}`.
    pub fn to_json(&self) -> Value {
        let params: Map<String, Value> = self
            .params
            .iter()
            .map(|(k, vals)| {
                let m: Map<String, Value> = vals
                    .iter()
                    .map(|(v, c)| {
                        (
                            v.clone(),
                            json!({ "layers": c.layers, "programs": c.programs.len() }),
                        )
                    })
                    .collect();
                (k.clone(), Value::Object(m))
            })
            .collect();
        json!({
            "programs": self.programs,
            "synth_programs": self.synth_programs,
            "sounding_layers": self.layers,
            "params": params,
            "gaps": self.gaps_json(),
        })
    }

    /// `[{id, title, audibility, layers, programs, score}]`, highest score first; `score` is programs
    /// times audibility.
    pub fn gaps_json(&self) -> Value {
        let rows: Vec<Value> = gaps::GAPS
            .iter()
            .map(|g| {
                let c = self.gaps.get(g.id).cloned().unwrap_or_default();
                let n = c.programs.len();
                json!({ "id": g.id, "title": g.title, "audibility": g.audibility,
                        "layers": c.layers, "programs": n, "score": n * usize::from(g.audibility) })
            })
            .collect();
        let mut rows = rows;
        rows.sort_by_key(|r| std::cmp::Reverse(r["score"].as_u64().unwrap_or(0)));
        Value::Array(rows)
    }

    /// Markdown table `| parameter | value | layers | programs |`, one row per value.
    pub fn to_markdown(&self) -> String {
        let mut s = format!(
            "{} programs, {} with a sounding Synth layer, {} sounding layers.\n",
            self.programs, self.synth_programs, self.layers
        );
        s.push_str("\n| gap | title | audibility | layers | programs | score |\n|---|---|---|---|---|---|\n");
        if let Value::Array(rows) = self.gaps_json() {
            for r in rows {
                s.push_str(&format!(
                    "| {} | {} | {} | {} | {} | {} |\n",
                    r["id"].as_str().unwrap_or(""),
                    r["title"].as_str().unwrap_or(""),
                    r["audibility"],
                    r["layers"],
                    r["programs"],
                    r["score"]
                ));
            }
        }
        s.push_str("\n| parameter | value | layers | programs |\n|---|---|---|---|\n");
        for (k, vals) in &self.params {
            for (v, c) in vals {
                s.push_str(&format!(
                    "| `{k}` | {v} | {} | {} |\n",
                    c.layers,
                    c.programs.len()
                ));
            }
        }
        s
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nord_core::cbin::{FxDecoded, SynthLayerDecoded};
    use nord_core::synth::SynthOscMode;
    use std::io::BufReader;
    use std::path::PathBuf;

    /// A program with Synth layers A and C sounding (scene I) and B off.
    fn program(a: SynthOscMode, c: SynthOscMode) -> ProgramDecoded {
        let mut p = ProgramDecoded::default();
        p.global.section_enable_i = 0b001;
        p.global.section_enable_ii = 0;
        p.global.scene_1_mask = 0b101 << SYNTH_A_BIT;
        p.global.scene_2_mask = 0;
        p.synth.layer_a = SynthLayerDecoded {
            osc_mode: a,
            ..SynthLayerDecoded::default()
        };
        p.synth.layer_c = SynthLayerDecoded {
            osc_mode: c,
            ..SynthLayerDecoded::default()
        };
        p.synth.fx_a = FxDecoded::default();
        p
    }

    #[test]
    fn masks_pick_the_sounding_layers_and_a_bare_section_enable_means_layer_a() {
        let p = program(SynthOscMode::Analog, SynthOscMode::Fm);
        assert_eq!(sounding_layers(&p), [true, false, true]);
        let mut q = ProgramDecoded::default();
        q.global.section_enable_i = 0b001;
        q.global.scene_1_mask = 0;
        q.global.section_enable_ii = 0;
        q.global.scene_2_mask = 0;
        assert_eq!(sounding_layers(&q), [true, false, false]);
        q.global.section_enable_i = 0;
        assert_eq!(sounding_layers(&q), [false; 3]);
    }

    #[test]
    fn layers_and_programs_are_counted_per_value() {
        let mut u = Usage::default();
        u.add_program(
            0,
            &program(SynthOscMode::Analog, SynthOscMode::Analog),
            None,
        );
        u.add_program(1, &program(SynthOscMode::Fm, SynthOscMode::Analog), None);
        let mut silent = ProgramDecoded::default();
        silent.global.section_enable_i = 0;
        silent.global.section_enable_ii = 0;
        silent.global.scene_1_mask = 0;
        silent.global.scene_2_mask = 0;
        u.add_program(2, &silent, None);
        assert_eq!((u.programs, u.synth_programs, u.layers), (3, 2, 4));
        assert_eq!(u.count("osc.mode", "Analog"), (3, 2));
        assert_eq!(u.count("osc.mode", "Fm"), (1, 1));
        assert_eq!(u.count("program.synth_layers_sounding", "2"), (2, 2));
        assert_eq!(u.count("osc.mode", "Sample"), (0, 0));
    }

    #[test]
    fn sample_layers_carry_the_folder_of_their_entry() {
        assert_eq!(
            sample_category("Samp Lib/Strings/Cello Sus.nsmp4"),
            "Strings"
        );
        assert_eq!(sample_category("loose.nsmp4"), "?");
        let mut u = Usage::default();
        let p = program(SynthOscMode::Sample, SynthOscMode::Analog);
        let refs = ProgramSoundRefs {
            synth_a: Some("Samp Lib/Brass/Horn.nsmp4".to_owned()),
            ..ProgramSoundRefs::default()
        };
        u.add_program(0, &p, Some(&refs));
        assert_eq!(u.count("osc.sample.category", "Brass"), (1, 1));
        let mut v = Usage::default();
        v.add_program(0, &p, None);
        assert_eq!(v.count("osc.sample.category", "unresolved"), (1, 1));
    }

    #[test]
    fn json_and_markdown_list_every_recorded_value() {
        let mut u = Usage::default();
        u.add_program(
            0,
            &program(SynthOscMode::Analog, SynthOscMode::Analog),
            None,
        );
        let j = u.to_json();
        assert_eq!(j["sounding_layers"], 2);
        assert_eq!(j["params"]["osc.mode"]["Analog"]["layers"], 2);
        assert_eq!(j["params"]["osc.mode"]["Analog"]["programs"], 1);
        let md = u.to_markdown();
        assert!(md.contains("| `osc.mode` | Analog | 2 | 1 |"));
    }

    #[test]
    fn gaps_count_layers_and_programs_and_rank_by_programs_times_audibility() {
        let mut u = Usage::default();
        u.add_program(0, &program(SynthOscMode::Analog, SynthOscMode::Fm), None);
        u.add_program(1, &program(SynthOscMode::Fm, SynthOscMode::Fm), None);
        let rows = u.gaps_json();
        let rows = rows.as_array().unwrap();
        let get = |id: &str| rows.iter().find(|r| r["id"] == id).unwrap().clone();
        // G16 (FM placeholders): 3 FM layers in 2 programs, audibility 5.
        assert_eq!(get("G16")["layers"], 3);
        assert_eq!(get("G16")["programs"], 2);
        assert_eq!(get("G16")["score"], 10);
        let scores: Vec<u64> = rows.iter().map(|r| r["score"].as_u64().unwrap()).collect();
        assert!(
            scores.windows(2).all(|w| w[0] >= w[1]),
            "highest score first"
        );
        assert!(u.to_markdown().contains("| G16 |"));
    }

    fn backup_path() -> Option<PathBuf> {
        let p = std::env::var_os("NS4_FACTORY_BACKUP")
            .map(PathBuf::from)
            .unwrap_or_else(|| {
                PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                    .join("../../.reference/Nord Stage 4 Factory Restore RevK v1.66.ns4b")
            });
        p.is_file().then_some(p)
    }

    /// VERIFIED (local bank only): every sounding layer has exactly one oscillator mode, so the
    /// `osc.mode` tallies add up to the layer total. Returns early without the bank (D20, D128).
    #[test]
    fn factory_bank_tallies_are_consistent_when_the_bank_is_present() {
        let Some(path) = backup_path() else {
            eprintln!("skipped: factory backup not found in .reference/ or NS4_FACTORY_BACKUP");
            return;
        };
        let archive = nord_core::cbin::Ns4BackupArchive::open(&path).expect("open backup");
        let mut file = BufReader::new(std::fs::File::open(&path).unwrap());
        let mut u = Usage::default();
        for (i, e) in archive.entries_with_ext(".ns4p").iter().enumerate() {
            let bytes = archive.read_entry(&mut file, &e.name).expect("read entry");
            let prog = nord_core::cbin::CbinFile::parse(&bytes)
                .and_then(|c| c.decode_program())
                .expect("decode program");
            u.add_program(i, &prog, None);
        }
        assert_eq!(u.programs, 384);
        let modes: usize = u.params["osc.mode"].values().map(|c| c.layers).sum();
        assert_eq!(modes, u.layers);
    }
}
