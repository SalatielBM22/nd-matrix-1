//! The gap list of `docs/research/synth-fast-engine-audit.md`: each gap is a predicate over the
//! facts of one sounding layer, so the number of factory layers and programs it touches comes
//! straight from the bank. `audibility` (1 to 5) is a reviewer judgement, not a measurement:
//! ASSUMED, see the audit's section 4 for the reason given per gap.

use super::facts::Fact;
use std::collections::HashMap;

/// Facts of one layer keyed by parameter (first value wins; every key is single valued except
/// none today).
pub struct Layer<'a>(HashMap<&'a str, &'a str>);

impl<'a> Layer<'a> {
    /// Index of `facts`.
    pub fn new(facts: &'a [Fact]) -> Self {
        let mut m = HashMap::new();
        for (k, v) in facts {
            m.entry(k.as_str()).or_insert(v.as_str());
        }
        Self(m)
    }

    /// `true` when `key` has exactly `value`.
    pub fn is(&self, key: &str, value: &str) -> bool {
        self.0.get(key) == Some(&value)
    }

    /// `true` when `key` has one of `values`.
    pub fn any(&self, key: &str, values: &[&str]) -> bool {
        self.0.get(key).is_some_and(|v| values.contains(v))
    }

    /// `true` when `key` is present and is not `value`.
    pub fn not(&self, key: &str, value: &str) -> bool {
        self.0.get(key).is_some_and(|v| *v != value)
    }
}

/// One gap: id, short title, audibility 1..=5 and the layer predicate.
pub struct Gap {
    pub id: &'static str,
    pub title: &'static str,
    pub audibility: u8,
    pub test: fn(&Layer) -> bool,
}

/// ANALOG waves rendered by the legacy VA path (no firmware stage): they honour Unison.
const VA_WAVES: [&str; 11] = [
    "PURE:0",
    "PURE:1",
    "PURE:2",
    "PURE:3",
    "PURE:4",
    "PURE:5",
    "SUB OSC:1",
    "SUB OSC:2",
    "SYNC:0",
    "SHAPE:0",
    "SHAPE:1",
];

/// ANALOG waves that play a stand-in of another kind (plain saw or sine, idle pulse word).
const PLACEHOLDER_WAVES: [&str; 11] = [
    "PURE:0",
    "PURE:1",
    "PURE:3",
    "PURE:4",
    "PURE:5",
    "SHAPE:1",
    "SUB OSC:1",
    "SUB OSC:2",
    "SYNC:0",
    "SYNC:4",
    "SYNC:5",
];

fn unison_on(l: &Layer) -> bool {
    l.not("unison", "0")
}

fn va_path(l: &Layer) -> bool {
    l.is("osc.mode", "Analog")
        && (l.any("osc.analog.wave", &VA_WAVES) || l.is("osc.analog.wave", "SHAPE SINE:6"))
        || l.is("osc.mode", "Wavetable")
}

/// Every gap, in id order. Predicates read the fact keys of `facts.rs`, `facts_layer.rs`,
/// `combos.rs`, `raw_bits.rs` and `sample_facts.rs`.
pub const GAPS: &[Gap] = &[
    Gap { id: "G01", title: "SAMPLES velocity layers ignored (first zone covering the key always plays; fixed in the engine, population only)", audibility: 5,
        test: |l| l.is("sample.velocity_partial_range", "yes") },
    Gap { id: "G02", title: "Unison knob ignored on firmware-stage ANALOG waves", audibility: 4,
        test: |l| l.is("osc.mode", "Analog") && unison_on(l) && !va_path(l) },
    Gap { id: "G03", title: "Unison level 3 to 6 dB low on the VA and WAVE paths", audibility: 4,
        test: |l| unison_on(l) && va_path(l) },
    Gap { id: "G04", title: "Unison ignored on FM layers (SAMPLES unison is rendered)", audibility: 4,
        test: |l| unison_on(l) && l.is("osc.mode", "Fm") },
    Gap { id: "G05", title: "Filter type LP+HP (raw 3) plays as LP12", audibility: 5,
        test: |l| l.is("filter.on", "on") && l.is("filter.type_raw", "3") },
    Gap { id: "G06", title: "Resonance knob scaled by 0.95: peak Q several times too low at high settings (fixed in the engine, population only)", audibility: 3,
        test: |l| l.is("filter.on", "on") && l.any("filter.resonance", &["0.5..0.75", ">=0.75"]) },
    Gap { id: "G07", title: "Cutoff unit, per-wave row and per-type factors are fitted, not firmware", audibility: 3,
        test: |l| l.is("filter.on", "on") },
    Gap { id: "G08", title: "Envelope rate tables are the stale sweep (up to 2.5x off)", audibility: 2,
        test: |_| true },
    Gap { id: "G09", title: "Amp envelope has no 0.5 stop level: finite Decay falls to silence", audibility: 3,
        test: |l| l.not("amp.decay_ms", "hold") },
    Gap { id: "G10", title: "Filter envelope depth: 8 octaves model against the 127 semitone firmware law", audibility: 3,
        test: |l| l.is("filter.on", "on") && l.not("filter.env_amount", "<0.05") },
    Gap { id: "G11", title: "LFO to cutoff depth about 3x too shallow (0.8 factor)", audibility: 4,
        test: |l| l.is("lfo.dest", "FilterCutoff") && l.not("lfo.amount", "<0.05") },
    Gap { id: "G12", title: "LFO to Osc Ctrl does not reach stage, SHAPE, SUPER or SAMPLES oscillators", audibility: 4,
        test: |l| l.is("lfo.dest", "OscCtrl") && l.any("osc.mode", &["Analog", "Sample"])
            && !l.any("osc.analog.wave", &["PURE:3", "PURE:4", "PURE:5"]) },
    Gap { id: "G13", title: "Osc envelope to Osc Ctrl does not reach ANALOG or SAMPLES oscillators", audibility: 4,
        test: |l| l.is("oscenv.target", "osc_ctrl") && l.any("osc.mode", &["Analog", "Sample"]) },
    Gap { id: "G14", title: "Osc Ctrl to stage shape word only checked at the idle word", audibility: 2,
        test: |l| l.is("osc.mode", "Analog") && l.not("osc.ctrl", "<0.05") },
    Gap { id: "G15", title: "WAVE oscillators play a synthetic 64-table bank", audibility: 5,
        test: |l| l.is("osc.mode", "Wavetable") },
    Gap { id: "G16", title: "FM ratio, feedback and sub oscillator are placeholders", audibility: 5,
        test: |l| l.is("osc.mode", "Fm") },
    Gap { id: "G17", title: "ANALOG waves with a stand-in oscillator (sine, triangle, pulses, sub, sync 0, shape saw)", audibility: 3,
        test: |l| l.any("osc.analog.wave", &PLACEHOLDER_WAVES) },
    Gap { id: "G18", title: "Vibrato WHL and A.T. are not wired to the controllers (fixed in the engine, population only)", audibility: 4,
        test: |l| l.any("vibrato.mode", &["WHL", "A.T."]) },
    Gap { id: "G19", title: "Synth SUSTPED program bit ignored: CC64 never holds synth notes", audibility: 3,
        test: |l| l.is("layer.sustped", "on") },
    Gap { id: "G20", title: "Master Clock sync: LFO ignores it, arpeggiator tempo coupling open (OQ39)", audibility: 3,
        test: |l| l.is("lfo.mst_clk", "on") || l.is("arp.mst_clk", "on") },
    Gap { id: "G21", title: "Polyphony 16 per layer and quietest-voice stealing have no firmware evidence", audibility: 1,
        test: |l| l.is("voice.mono", "off") },
    Gap { id: "G22", title: "Arpeggiator RANDOM, ZIGZAG, Poly and KB sync are native assumptions", audibility: 3,
        test: |l| l.is("arp.direction", "RANDOM") || l.is("arp.zigzag", "on")
            || l.is("arp.mode", "Poly") || l.is("arp.kb_sync", "on") },
    Gap { id: "G23", title: "Glide law and scale are assumed", audibility: 3,
        test: |l| l.not("voice.glide", "<0.05") },
    Gap { id: "G24", title: "Mono, legato and voice priority semantics unverified", audibility: 3,
        test: |l| l.is("voice.mono", "on") || l.is("voice.legato", "on") || l.not("voice.priority", "none") },
    Gap { id: "G25", title: "SAMPLES Natural / No Dyn / Fast Atk option (kSmpDynamic) not decoded", audibility: 3,
        test: |l| l.not("raw.smp_dynamic", "0") },
    Gap { id: "G26", title: "SAMPLES loops: loop points and crossfade unverified, no release samples", audibility: 2,
        test: |l| l.is("osc.mode", "Sample") && l.any("sample.loop", &["looped", "mixed"]) },
    Gap { id: "G27", title: "SAMPLES pitch: 12-TET from the zone root, firmware zone key and tune unknown", audibility: 2,
        test: |l| l.is("osc.mode", "Sample") },
    Gap { id: "G28", title: "SAMPLES ignore fine and coarse tune", audibility: 3,
        test: |l| l.is("osc.mode", "Sample") && (l.not("pitch.fine_cents", "0") || l.not("pitch.coarse_semi", "0")) },
    Gap { id: "G29", title: "Osc envelope to pitch depth: 12 semitone default against the 48 semitone firmware law", audibility: 4,
        test: |l| l.is("oscenv.target", "pitch") },
    Gap { id: "G30", title: "Filter Drive is decoded but plays nothing on the strip chain", audibility: 3,
        test: |l| l.is("filter.on", "on") && l.not("filter.drive", "0.00") },
    Gap { id: "G31", title: "Per-layer FX chain: engine reverb FDN and Mod 2 / amp stand-ins by default", audibility: 2,
        test: |l| l.any("fx.reverb.type_raw", &["0", "1", "2", "3", "4", "5"]) },
    Gap { id: "G32", title: "Pitch Stick enable and range of the program are not decoded", audibility: 2,
        test: |l| l.is("raw.pstick_enable", "0") || l.not("raw.pitch_stick_range", "1") },
    Gap { id: "G33", title: "Layer pan field decoded but unused", audibility: 2,
        test: |l| l.not("layer.pan", "<0.01") },
    Gap { id: "G34", title: "LFO scope: one free-running phase per layer, no key sync or delay", audibility: 2,
        test: |l| l.not("lfo.dest", "Off") },
];

#[cfg(test)]
mod tests {
    use super::*;

    fn facts(kv: &[(&str, &str)]) -> Vec<Fact> {
        kv.iter()
            .map(|(k, v)| ((*k).to_owned(), (*v).to_owned()))
            .collect()
    }

    fn hits(kv: &[(&str, &str)]) -> Vec<&'static str> {
        let f = facts(kv);
        let l = Layer::new(&f);
        GAPS.iter().filter(|g| (g.test)(&l)).map(|g| g.id).collect()
    }

    #[test]
    fn ids_are_unique_ordered_and_audibility_is_one_to_five() {
        let ids: Vec<&str> = GAPS.iter().map(|g| g.id).collect();
        let mut sorted = ids.clone();
        sorted.sort_unstable();
        sorted.dedup();
        assert_eq!(ids, sorted);
        assert!(GAPS.iter().all(|g| (1..=5).contains(&g.audibility)));
    }

    #[test]
    fn unison_gaps_split_by_the_render_path() {
        let stage = hits(&[
            ("osc.mode", "Analog"),
            ("osc.analog.wave", "SUPER:0"),
            ("unison", "2"),
        ]);
        assert!(stage.contains(&"G02") && !stage.contains(&"G03"));
        let va = hits(&[
            ("osc.mode", "Analog"),
            ("osc.analog.wave", "PURE:2"),
            ("unison", "1"),
        ]);
        assert!(va.contains(&"G03") && !va.contains(&"G02"));
        let sample = hits(&[("osc.mode", "Sample"), ("unison", "3")]);
        assert!(!sample.contains(&"G04"), "SAMPLES unison is rendered");
        let fm = hits(&[("osc.mode", "Fm"), ("unison", "3")]);
        assert!(fm.contains(&"G04"));
        assert!(!hits(&[("osc.mode", "Sample"), ("unison", "0")]).contains(&"G04"));
    }

    #[test]
    fn filter_gaps_need_the_filter_on() {
        assert!(hits(&[("filter.on", "on"), ("filter.type_raw", "3")]).contains(&"G05"));
        assert!(!hits(&[("filter.on", "off"), ("filter.type_raw", "3")]).contains(&"G05"));
        assert!(hits(&[("filter.on", "on"), ("filter.resonance", ">=0.75")]).contains(&"G06"));
        assert!(!hits(&[("filter.on", "on"), ("filter.resonance", "<0.05")]).contains(&"G06"));
    }

    #[test]
    fn fixed_gaps_say_they_are_fixed_in_the_engine() {
        // G01, G06 and G18 are fixed (audit s10); the tool still counts their population.
        for id in ["G01", "G06", "G18"] {
            let g = GAPS.iter().find(|g| g.id == id).unwrap();
            assert!(g.title.contains("fixed in the engine"), "{id}: {}", g.title);
        }
    }

    #[test]
    fn a_layer_with_no_facts_only_hits_the_universal_gap() {
        assert_eq!(hits(&[]), vec!["G08"]);
    }

    #[test]
    fn sample_and_controller_gaps_follow_their_facts() {
        let h = hits(&[
            ("osc.mode", "Sample"),
            ("sample.velocity_partial_range", "yes"),
            ("sample.loop", "looped"),
            ("voice.mono", "off"),
        ]);
        for id in ["G01", "G26", "G27", "G21"] {
            assert!(h.contains(&id), "{id}");
        }
        assert!(hits(&[("vibrato.mode", "WHL")]).contains(&"G18"));
        assert!(!hits(&[("vibrato.mode", "DLY")]).contains(&"G18"));
    }
}
