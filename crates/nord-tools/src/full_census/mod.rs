//! Native side of the full-sound census against the LLE (`tools/lle_full_census.py`): what of a
//! factory program the oracle has to bind, the wet / dry variants and the event list on the
//! ARM-tick time axis. Offline tooling only.

use nord_core::cbin::{FxDecoded, ProgramDecoded, ProgramSoundRefs};
use nord_core::engine::{FirmwareRouting, Stage4Engine};
use nord_core::synth::SynthOscMode;

mod dry;
mod events;
mod same_input;
pub use dry::{dry_program_bytes, only_effects_bytes, EFFECT_KINDS};
pub use events::parse_event;
pub use same_input::{fx_with, single_source, transfer, FX_SWITCHES};

/// VERIFIED: frame rate of the LLE host buffer (`nord_sharc::audio_clock::FRAME_RATE_HZ`,
/// checked by the test `the_rate_is_the_lle_host_rate`), so both sides share a time axis.
pub const RATE: f64 = 43_402.343_75;
/// VERIFIED: ARM timer ticks per second of the LLE run (`lle_engine_run --ticks`).
pub const TICKS_PER_SECOND: f64 = 24_000.0;

/// Host frame of ARM tick `tick`.
pub fn frame_of_tick(tick: u64) -> usize {
    (tick as f64 / TICKS_PER_SECOND * RATE).round() as usize
}

/// Every effect block of a program: organ, piano A and B, synth A, B and C.
fn blocks(p: &mut ProgramDecoded) -> [&mut FxDecoded; 6] {
    [
        &mut p.organ.fx,
        &mut p.piano.fx_a,
        &mut p.piano.fx_b,
        &mut p.synth.fx_a,
        &mut p.synth.fx_b,
        &mut p.synth.fx_c,
    ]
}

const BLOCK_NAMES: [&str; 6] = ["org", "pno1", "pno2", "syn1", "syn2", "syn3"];

/// Clears every per-layer effect and the master compressor, for the dry variant.
pub fn make_dry(p: &mut ProgramDecoded) {
    for f in blocks(p) {
        f.mod1_enabled = false;
        f.mod2_enabled = false;
        f.amp_enabled = false;
        f.comp_enabled = false;
        f.delay_enabled = false;
        f.reverb_enabled = false;
    }
    p.global.master_compressor = 0.0;
}

/// The layers that sound when the program loads: bits 0 and 1 organ A and B, 2 and 3 piano A and
/// B, 4 to 6 synth A to C (scene I). The layer flags of a section that is switched off do not
/// count. Read with [`FirmwareRouting::On`], which the renders use by default
/// (`FirmwareOptions::default`) and the oracle follows: a bare engine falls back to other layers
/// when the scene mask is empty.
pub fn sounding_mask(p: &ProgramDecoded) -> u8 {
    let mut engine = Stage4Engine::new(48_000.0);
    engine.apply_program(p);
    engine.set_firmware_routing(FirmwareRouting::On);
    engine.scene.scene_1_mask
}

/// Whether the layer behind effect block `i` of [`blocks`] sounds under `mask`.
fn layer_on(mask: u8, i: usize) -> bool {
    let bits = [0b11, 1 << 2, 1 << 3, 1 << 4, 1 << 5, 1 << 6];
    mask & bits[i] != 0
}

/// The synth layers of `p` that sound under `mask`, each with its reference.
fn synth_on<T>(p: &ProgramDecoded, refs: [T; 3], mask: u8) -> Vec<(SynthOscMode, T)> {
    [&p.synth.layer_a, &p.synth.layer_b, &p.synth.layer_c]
        .into_iter()
        .zip(refs)
        .enumerate()
        .filter(|(i, _)| layer_on(mask, 3 + i))
        .map(|(_, (l, r))| (l.osc_mode, r))
        .collect()
}

/// The effects that are on in the blocks of enabled layers, e.g. `org:amp,rvb syn1:dly`.
pub fn fx_summary(p: &mut ProgramDecoded) -> String {
    let mask = sounding_mask(p);
    let mut out = Vec::new();
    for (i, f) in blocks(p).into_iter().enumerate() {
        if !layer_on(mask, i) {
            continue;
        }
        let on: Vec<&str> = [
            ("mod1", f.mod1_enabled),
            ("mod2", f.mod2_enabled),
            ("amp", f.amp_enabled),
            ("comp", f.comp_enabled),
            ("dly", f.delay_enabled),
            ("rvb", f.reverb_enabled),
        ]
        .iter()
        .filter_map(|(n, on)| on.then_some(*n))
        .collect();
        if !on.is_empty() {
            out.push(format!("{}:{}", BLOCK_NAMES[i], on.join(",")));
        }
    }
    out.join(" ")
}

/// Engines of the sounding layers, in the order `organ`, `piano`, `synth`, `sample` (a synth
/// layer in SAMPLE mode counts as `sample`).
pub fn engines(p: &ProgramDecoded) -> Vec<&'static str> {
    let mask = sounding_mask(p);
    let synth = synth_on(p, [(), (), ()], mask);
    let sampled = |s: bool| synth.iter().any(|l| (l.0 == SynthOscMode::Sample) == s);
    [
        ("organ", layer_on(mask, 0)),
        ("piano", layer_on(mask, 1) || layer_on(mask, 2)),
        ("synth", sampled(false)),
        ("sample", sampled(true)),
    ]
    .into_iter()
    .filter_map(|(n, on)| on.then_some(n))
    .collect()
}

/// Piano bit of `section_enable_i` / `_ii` (organ is `0b100`, synth `0b001`).
/// VERIFIED: `nord_core::engine::routing::default_layer_a`, checked by
/// `engines_and_a_muted_piano`.
const PIANO_SECTION: u8 = 0b010;

/// Switches both piano layers off (the native side of a mixed program the oracle plays without
/// its piano).
pub fn mute_piano(p: &mut ProgramDecoded) {
    p.piano.layer_a.enabled = false;
    p.piano.layer_b.enabled = false;
    p.global.scene_1_mask &= !0b1100;
    p.global.scene_2_mask &= !0b1100;
    // an enabled section with no layer bit plays layer A (`default_layer_a`): switch it off too
    p.global.section_enable_i &= !PIANO_SECTION;
    p.global.section_enable_ii &= !PIANO_SECTION;
}

/// Reverb type to hand the oracle (`lle_engine_run --fx-reverb`): the first enabled layer with
/// reverb on, in the order synth, piano, organ. VERIFIED: `FxDecoded::reverb_type4` is the `kRvbType` value `0..=11`
/// (`docs/research/fx-reverb-names.md`), not the 3-bit model field `reverb_type_raw`. ASSUMED: one
/// type stands for the program (the oracle edits all its FX core 1 units at once).
pub fn oracle_reverb_type(p: &mut ProgramDecoded) -> Option<u8> {
    let mask = sounding_mask(p);
    let all = blocks(p);
    [3, 4, 5, 1, 2, 0]
        .into_iter()
        .find(|&i| layer_on(mask, i) && all[i].reverb_enabled)
        .map(|i| all[i].reverb_type4())
}

/// The sounds the oracle binds for a program: one sample and one piano (its harness takes one of
/// each), and whether the program asks for more than that.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct OracleSounds {
    pub sample: Option<String>,
    /// Another enabled SAMPLE layer uses a different multisample than `sample`.
    pub sample_stand_in: bool,
    /// A sounding SAMPLE layer has a non-zero octave. EMPIRICAL: the oracle's bound pitch entry
    /// does not follow it (`docs/research/native-vs-lle-full-sound.md` s3), so such a program is
    /// not comparable.
    pub sample_octave: bool,
    pub piano: Option<String>,
    /// Piano layer of `piano`: `A` or `B`.
    pub piano_layer: char,
    /// Both piano layers are on; the oracle plays `piano_layer` only.
    pub piano_one_of_two: bool,
}

/// [`OracleSounds`] of a program whose references are `refs`.
pub fn oracle_sounds(p: &ProgramDecoded, refs: &ProgramSoundRefs) -> OracleSounds {
    let mask = sounding_mask(p);
    let synth = [&refs.synth_a, &refs.synth_b, &refs.synth_c];
    let samples: Vec<&String> = synth_on(p, synth, mask)
        .into_iter()
        .filter(|(mode, _)| *mode == SynthOscMode::Sample)
        .filter_map(|(_, r)| r.as_ref())
        .collect();
    let sample_octave = [&p.synth.layer_a, &p.synth.layer_b, &p.synth.layer_c]
        .into_iter()
        .enumerate()
        .any(|(i, l)| layer_on(mask, 3 + i) && l.osc_mode == SynthOscMode::Sample && l.octave != 0);
    let (on_a, on_b) = (layer_on(mask, 1), layer_on(mask, 2));
    let a = on_a.then(|| refs.piano_a.clone()).flatten();
    let b = on_b.then(|| refs.piano_b.clone()).flatten();
    OracleSounds {
        sample: samples.first().map(|s| s.to_string()),
        sample_stand_in: samples.iter().any(|s| Some(s) != samples.first()),
        sample_octave,
        piano_layer: if a.is_none() && b.is_some() { 'B' } else { 'A' },
        piano_one_of_two: on_a && on_b,
        piano: a.or(b),
    }
}

/// File-system safe name of a backup entry (`Bank_A__12dB_Sweep`), as `lle_program_census.slug`.
pub fn slug(entry: &str) -> String {
    let p = std::path::Path::new(entry);
    let part = |s: Option<&std::ffi::OsStr>| s.and_then(|s| s.to_str()).unwrap_or("").to_string();
    let raw = format!(
        "{}__{}",
        part(p.parent().and_then(|d| d.file_name())),
        part(p.file_stem())
    );
    let mut out = String::new();
    for c in raw.chars() {
        if c.is_ascii_alphanumeric() {
            out.push(c);
        } else if !out.ends_with('_') || c == '_' {
            out.push('_');
        }
    }
    out.trim_matches('_').to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rate_is_the_lle_host_rate() {
        assert_eq!(RATE, nord_sharc::audio_clock::FRAME_RATE_HZ);
        assert_eq!(frame_of_tick(14_000), 25_318);
    }

    fn program() -> ProgramDecoded {
        let mut p = ProgramDecoded::default();
        p.organ.layer_a_enabled = false;
        p.organ.layer_b_enabled = false;
        p.piano.layer_a.enabled = false;
        p.piano.layer_b.enabled = false;
        p.synth.layer_a.enabled = true;
        p.synth.layer_b.enabled = false;
        p.synth.layer_c.enabled = false;
        for f in blocks(&mut p) {
            f.mod1_enabled = false;
            f.mod2_enabled = false;
            f.amp_enabled = false;
            f.comp_enabled = false;
            f.delay_enabled = false;
            f.reverb_enabled = false;
        }
        p.global.scene_1_mask = 1 << 4;
        p.global.section_enable_i = 0b001; // synth only, as the mask
        p
    }

    #[test]
    fn a_section_that_is_off_does_not_sound() {
        let mut p = program();
        p.organ.layer_a_enabled = true;
        assert_eq!(sounding_mask(&p), 1 << 4);
        assert_eq!(engines(&p), vec!["synth"]);
    }

    #[test]
    fn an_empty_scene_mask_is_read_as_the_firmware_does() {
        let mut p = program();
        p.global.scene_1_mask = 0;
        // layer flags of sections that are off, as in `Burning Lead`
        p.organ.layer_a_enabled = true;
        p.piano.layer_a.enabled = true;
        assert_eq!(sounding_mask(&p), 1 << 4);
        assert_eq!(engines(&p), vec!["synth"]);
    }

    #[test]
    fn dry_switches_every_effect_and_the_master_compressor_off() {
        let mut p = program();
        p.global.master_compressor = 3.0;
        p.synth.fx_a.delay_enabled = true;
        p.synth.fx_a.reverb_enabled = true;
        assert_eq!(fx_summary(&mut p), "syn1:dly,rvb");
        make_dry(&mut p);
        assert_eq!(fx_summary(&mut p), "");
        assert_eq!(p.global.master_compressor, 0.0);
    }

    #[test]
    fn effects_of_a_layer_that_is_off_are_not_counted() {
        let mut p = program();
        p.organ.fx.reverb_enabled = true;
        p.organ.fx.reverb_type_raw = 5;
        p.organ.fx.amp_type_new = 0;
        assert_eq!(fx_summary(&mut p), "");
        assert_eq!(oracle_reverb_type(&mut p), None);
        p.global.scene_1_mask |= 1;
        assert_eq!(
            oracle_reverb_type(&mut p),
            Some(10),
            "model 5, no variation"
        );
        p.synth.fx_a.reverb_enabled = true;
        p.synth.fx_a.reverb_type_raw = 3;
        p.synth.fx_a.amp_type_new = 0x100; // the variation bit
        assert_eq!(
            oracle_reverb_type(&mut p),
            Some(7),
            "kRvbType, not the model"
        );
    }

    #[test]
    fn oracle_sounds_takes_the_first_sample_and_one_piano() {
        let mut p = program();
        p.synth.layer_a.osc_mode = SynthOscMode::Sample;
        p.synth.layer_b.enabled = true;
        p.synth.layer_b.osc_mode = SynthOscMode::Sample;
        p.global.scene_1_mask = 0b0011_1000;
        let refs = ProgramSoundRefs {
            piano_a: Some("a.npno".into()),
            piano_b: Some("b.npno".into()),
            synth_a: Some("x.nsmp4".into()),
            synth_b: Some("y.nsmp4".into()),
            synth_c: None,
        };
        let s = oracle_sounds(&p, &refs);
        assert_eq!(s.sample.as_deref(), Some("x.nsmp4"));
        assert!(s.sample_stand_in);
        assert_eq!((s.piano.as_deref(), s.piano_layer), (Some("b.npno"), 'B'));
        assert!(!s.piano_one_of_two);
        assert!(!s.sample_octave);
        p.synth.layer_c.octave = -1; // not sounding
        p.synth.layer_b.octave = -1;
        assert!(oracle_sounds(&p, &refs).sample_octave);
        p.synth.layer_b.octave = 0;
        assert!(!oracle_sounds(&p, &refs).sample_octave);
        p.global.scene_1_mask |= 1 << 2;
        let s = oracle_sounds(&p, &refs);
        assert_eq!((s.piano.as_deref(), s.piano_layer), (Some("a.npno"), 'A'));
        assert!(s.piano_one_of_two);
    }

    #[test]
    fn engines_and_a_muted_piano() {
        let mut p = program();
        assert_eq!(engines(&p), vec!["synth"]);
        p.synth.layer_b.osc_mode = SynthOscMode::Sample;
        p.global.scene_1_mask = 0b0011_0110;
        assert_eq!(engines(&p), vec!["organ", "piano", "synth", "sample"]);
        mute_piano(&mut p);
        assert_eq!(engines(&p), vec!["organ", "synth", "sample"]);
        // with the piano section enabled, clearing the layer bits alone would bring layer A back
        let mut p = program();
        p.synth.layer_a.enabled = true;
        p.global.section_enable_i = 0b011;
        p.global.scene_1_mask = 0b0001_0100;
        assert_eq!(engines(&p), vec!["piano", "synth"]);
        mute_piano(&mut p);
        assert_eq!(engines(&p), vec!["synth"]);
    }

    #[test]
    fn slug_matches_the_program_census() {
        assert_eq!(slug("Program/Bank A/12dB Sweep.ns4p"), "Bank_A__12dB_Sweep");
        assert_eq!(slug("Program/Bank E/B3 & Pno.ns4p"), "Bank_E__B3_Pno");
    }
}
