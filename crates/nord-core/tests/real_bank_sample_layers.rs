//! Real-data check: a factory program's Sample layer renders bit-identically whether it sits on
//! Synth A, B or C (`docs/research/sample-layers-bc-lle-vs-core.md` s7, OQ75).
//!
//! Needs the factory backup (`Nord Stage 4 Factory Restore RevK v1.66.ns4b`, vendor data, never
//! committed, D20 / D128) in `.reference/`, or the path in `NS4_FACTORY_BACKUP`. Without it the
//! test returns early, so CI stays green. `NS4_SAMPLE_LAYERS_ALL=1` widens it to every program of
//! the bank (run it with `--release`).

use nord_core::cbin::{CbinFile, Ns4BackupArchive, ProgramDecoded};
use nord_core::engine::Stage4Engine;
use nord_core::midi::MidiEvent;
use nord_core::synth::SynthOscMode;
use std::io::BufReader;
use std::path::PathBuf;

const BACKUP_NAME: &str = "Nord Stage 4 Factory Restore RevK v1.66.ns4b";

/// The programs of the note's own-sample run (s5, s6).
const PROGRAMS: [&str; 4] = [
    "Program/Bank A/Acoustic Guitar.ns4p",
    "Program/Bank E/Pillow Fight.ns4p",
    "Program/Bank F/Glass Pad.ns4p",
    "Program/Bank F/Bell Strings.ns4p",
];

fn backup_path() -> Option<PathBuf> {
    let p = std::env::var_os("NS4_FACTORY_BACKUP")
        .map(PathBuf::from)
        .unwrap_or_else(|| {
            PathBuf::from(env!("CARGO_MANIFEST_DIR"))
                .join("../../.reference")
                .join(BACKUP_NAME)
        });
    p.is_file().then_some(p)
}

/// `prog` with only synth layer `from` left on, moved to slot `to` with its FX rack.
fn placed(prog: &ProgramDecoded, from: usize, to: usize) -> ProgramDecoded {
    let mut p = prog.clone();
    p.organ.layer_a_enabled = false;
    p.organ.layer_b_enabled = false;
    p.piano.layer_a.enabled = false;
    p.piano.layer_b.enabled = false;
    let s = &mut p.synth;
    let (mut layer, fx) = [
        (&s.layer_a, &s.fx_a),
        (&s.layer_b, &s.fx_b),
        (&s.layer_c, &s.fx_c),
    ]
    .map(|(l, f)| (l.clone(), f.clone()))[from]
        .clone();
    for other in [&mut s.layer_a, &mut s.layer_b, &mut s.layer_c] {
        other.enabled = false;
    }
    layer.enabled = true;
    match to {
        0 => (s.layer_a, s.fx_a) = (layer, fx),
        1 => (s.layer_b, s.fx_b) = (layer, fx),
        _ => (s.layer_c, s.fx_c) = (layer, fx),
    }
    p.global.scene_1_mask = 1 << (4 + to);
    p.global.scene_2_mask = 1 << (4 + to);
    p
}

/// Main L/R of note 60 at velocity 100: 1.25 s held, then 0.25 s of release.
fn render(prog: &ProgramDecoded, slot: usize, sample: &[u8]) -> Vec<[f32; 2]> {
    let mut e = Stage4Engine::new(48_000.0);
    e.apply_program(prog);
    e.load_synth_nsmp4_bytes(slot, sample).expect("sample");
    e.handle_midi(MidiEvent::NoteOn {
        channel: 0,
        note: 60,
        velocity: 100,
    });
    (0..72_000)
        .map(|i| {
            if i == 60_000 {
                e.handle_midi(MidiEvent::NoteOff {
                    channel: 0,
                    note: 60,
                    velocity: 0,
                });
            }
            let f = e.render_frame_multi();
            [f[0], f[1]]
        })
        .collect()
}

#[test]
fn a_factory_sample_layer_sounds_the_same_on_a_b_and_c() {
    let Some(path) = backup_path() else {
        eprintln!("skipped: factory backup not found in .reference/ or NS4_FACTORY_BACKUP");
        return;
    };
    let archive = Ns4BackupArchive::open(&path).expect("open backup");
    let mut file = BufReader::new(std::fs::File::open(&path).unwrap());
    let names: Vec<String> = if std::env::var_os("NS4_SAMPLE_LAYERS_ALL").is_some() {
        let all = archive.entries_with_ext(".ns4p");
        all.iter().map(|e| e.name.clone()).collect()
    } else {
        PROGRAMS.iter().map(|s| s.to_string()).collect()
    };
    let (mut layers, mut audible) = (0usize, 0usize);
    for name in &names {
        let bytes = archive.read_entry(&mut file, name).expect("read entry");
        let prog = CbinFile::parse(&bytes)
            .and_then(|c| c.decode_program())
            .expect("decode");
        let refs = archive.resolve_program_sounds(&prog);
        let s = &prog.synth;
        let sources = [
            (&s.layer_a, &refs.synth_a),
            (&s.layer_b, &refs.synth_b),
            (&s.layer_c, &refs.synth_c),
        ];
        for (from, (layer, entry)) in sources.into_iter().enumerate() {
            if !layer.enabled || layer.osc_mode != SynthOscMode::Sample {
                continue;
            }
            let entry = entry
                .as_ref()
                .unwrap_or_else(|| panic!("{name}: layer {from} has no sample in the backup"));
            let sample = archive.read_entry(&mut file, entry).expect("sample entry");
            let on_a = render(&placed(&prog, from, 0), 0, &sample);
            for to in 1..3 {
                let moved = render(&placed(&prog, from, to), to, &sample);
                assert!(moved == on_a, "{name}: layer {from} differs in slot {to}");
            }
            layers += 1;
            audible += usize::from(on_a.iter().any(|f| f[0] != 0.0 || f[1] != 0.0));
        }
    }
    eprintln!(
        "{layers} sample layers in {} programs, {audible} audible",
        names.len()
    );
    assert!(audible > 0, "nothing sounded");
}
