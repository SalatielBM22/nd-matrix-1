//! Every command the modern GUI sends must reach the host, or be listed here with a reason.
//!
//! The modern GUI (`nord_gui::modern_ui`) is the plugin's editor. Its bays send `AudioCommand`s
//! (and the nested `OrganEdit` / `PianoEdit` / `SynthEdit` / `ProgramEdit` / `FxEdit`); a command
//! `map_command` rejects is silently dropped, so the control moves on screen and does nothing in
//! the host. This test scans the modern GUI sources for every command name and requires that
//! the probe (`probe_commands`, one sample per mapping arm) has a sample that writes a host
//! parameter, unless the name is in [`UI_ONLY`] (engine-only or GUI-only, with the reason).
//! A new control that sends a new command fails here until it is mapped or listed.

use super::map::map_command;
use super::probe::probe_commands;
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

/// Commands the sink handles without a parameter write (`ParamSink::apply`).
const SINK_ROUTED: [(&str, &str); 6] = [
    (
        "Midi",
        "notes go to the note queue; the mod wheel CC is a parameter",
    ),
    (
        "Keyboard",
        "notes go to the note queue; the mod wheel CC is a parameter",
    ),
    ("LoadProgram", "load queue (`load_job`)"),
    ("LoadPianoSound", "load queue (`load_job`)"),
    ("LoadSynthSample", "load queue (`load_job`)"),
    ("SetFirmwareOptions", "load queue (`load_job`)"),
];

/// Commands the modern GUI sends that have no host parameter, and why.
const UI_ONLY: [(&str, &str); 14] = [
    (
        "Program::LayerInit",
        "Layer Init resets engine state (Init chip of the strips); no host parameter",
    ),
    (
        "Organ::Zone",
        "KB ZONE is engine-only (`map_area`): no per-layer host parameter",
    ),
    (
        "Organ::AuxKb",
        "Aux KB assignment is engine-only (`map_area`)",
    ),
    (
        "Organ::SyncPreset",
        "SYNC is a momentary trigger with no writable host value",
    ),
    ("Piano::Zone", "KB ZONE is engine-only (`map_area`)"),
    (
        "Piano::AuxKb",
        "Aux KB assignment is engine-only (`map_area`)",
    ),
    ("Synth::Zone", "KB ZONE is engine-only (`map_synth`)"),
    (
        "Synth::AuxKb",
        "Aux KB assignment is engine-only (`map_synth`)",
    ),
    (
        "Program::Undo",
        "program edit history is engine state, not a host parameter",
    ),
    (
        "Program::ClearMorph",
        "morph assignments are engine state (`morph_assign`)",
    ),
    ("Program::PedalTap", "pedal tap gesture; no host parameter"),
    (
        "Program::MasterBpm",
        "the tempo is the host transport (`Stage4Params::sync_to_engine`)",
    ),
    (
        "SetSynthDetune",
        "legacy VA path (`synth_a.supersaw_detune`); no host parameter",
    ),
    (
        "SetSynthFilterModel",
        "legacy VA path (`synth_a.filter_model`); no host parameter",
    ),
];

/// `SynthParam`s the modern GUI sends that have no host parameter yet (the synth bank has no
/// `synthx_octave`, `synthx_osc_env_attack` or `synthx_osc_env_decay`).
const SYNTH_PARAM_UI_ONLY: [&str; 3] = ["Octave", "OscEnvAttack", "OscEnvDecay"];

const NESTED: [(&str, &str); 5] = [
    ("OrganEdit", "Organ"),
    ("PianoEdit", "Piano"),
    ("SynthEdit", "Synth"),
    ("ProgramEdit", "Program"),
    ("FxEdit", "Fx"),
];

fn rs_files(dir: &Path, out: &mut Vec<PathBuf>) {
    for e in std::fs::read_dir(dir).expect("modern_ui dir") {
        let p = e.expect("entry").path();
        if p.is_dir() {
            rs_files(&p, out);
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

fn ident_after(src: &str, at: usize) -> String {
    src[at..]
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect()
}

/// Command keys (`SetMasterVolume`, `Organ::Octave`, ...) used by the modern GUI sources.
fn scanned() -> BTreeSet<String> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../nord-gui/src/modern_ui");
    let mut files = Vec::new();
    rs_files(&root, &mut files);
    assert!(files.len() > 5, "modern_ui sources not found");
    let mut keys = BTreeSet::new();
    for f in files {
        let src = std::fs::read_to_string(&f).expect("read source");
        // Skip a file's own test module so test-only commands do not count.
        let src = src.split("#[cfg(test)]").next().unwrap_or("");
        let mut rest = src;
        while let Some(i) = rest.find("AudioCommand::") {
            let name = ident_after(rest, i + "AudioCommand::".len());
            let outer = ["Organ", "Piano", "Synth", "Program", "Fx"];
            if !outer.contains(&name.as_str()) && !name.is_empty() {
                keys.insert(name);
            }
            rest = &rest[i + 1..];
        }
        for (ty, short) in NESTED {
            let pat = format!("{ty}::");
            let mut rest = src;
            while let Some(i) = rest.find(&pat) {
                let before_ok = !rest[..i].ends_with(|c: char| c.is_alphanumeric());
                let name = ident_after(rest, i + pat.len());
                if before_ok && !name.is_empty() && name.chars().next().unwrap().is_uppercase() {
                    keys.insert(format!("{short}::{name}"));
                }
                rest = &rest[i + 1..];
            }
        }
    }
    keys
}

/// Key of a probe command from its `Debug` text.
fn probe_key(dbg: &str) -> String {
    let outer: String = dbg
        .chars()
        .take_while(|c| c.is_alphanumeric() || *c == '_')
        .collect();
    if ["Organ", "Piano", "Synth", "Program", "Fx"].contains(&outer.as_str()) {
        let inner = ident_after(dbg, outer.len() + 1);
        format!("{outer}::{inner}")
    } else {
        outer
    }
}

#[test]
fn every_command_of_the_modern_gui_reaches_the_host_or_is_listed_ui_only() {
    let probes: Vec<_> = probe_commands()
        .into_iter()
        .map(|c| (probe_key(&format!("{c:?}")), c))
        .collect();
    let routed: BTreeSet<&str> = SINK_ROUTED.iter().map(|(k, _)| *k).collect();
    let ui_only: BTreeSet<&str> = UI_ONLY.iter().map(|(k, _)| *k).collect();
    let mut missing = Vec::new();
    for key in scanned() {
        // `SynthEdit::Param` is checked per `SynthParam` below.
        if routed.contains(key.as_str()) || ui_only.contains(key.as_str()) {
            continue;
        }
        let samples: Vec<_> = probes.iter().filter(|(k, _)| *k == key).collect();
        if samples.is_empty() {
            missing.push(format!(
                "{key}: no probe sample (map it and add one, or list it UI-only)"
            ));
            continue;
        }
        for (_, cmd) in samples {
            let mut out = Vec::new();
            if !map_command(cmd, &mut out) || out.is_empty() {
                missing.push(format!("{key}: {cmd:?} writes no host parameter"));
            }
        }
    }
    assert!(
        missing.is_empty(),
        "dropped by the plugin:\n{}",
        missing.join("\n")
    );
}

#[test]
fn every_synth_param_of_the_modern_gui_is_probed_and_mapped() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../nord-gui/src/modern_ui");
    let mut files = Vec::new();
    rs_files(&root, &mut files);
    let mut names = BTreeSet::new();
    for f in files {
        let src = std::fs::read_to_string(&f).expect("read source");
        let mut rest = src.split("#[cfg(test)]").next().unwrap_or("");
        while let Some(i) = rest.find("SynthParam::") {
            names.insert(ident_after(rest, i + "SynthParam::".len()));
            rest = &rest[i + 1..];
        }
    }
    assert!(!names.is_empty());
    let mut bad = Vec::new();
    for n in names {
        if SYNTH_PARAM_UI_ONLY.contains(&n.as_str()) {
            continue;
        }
        let hit = probe_commands().into_iter().find(|c| {
            let d = format!("{c:?}");
            d.starts_with("Synth(Param(")
                && (d.contains(&format!(", {n}(")) || d.contains(&format!(", {n} {{")))
        });
        let Some(cmd) = hit else {
            bad.push(format!("SynthParam::{n}: no probe sample"));
            continue;
        };
        let mut out = Vec::new();
        if !map_command(&cmd, &mut out) || out.is_empty() {
            bad.push(format!("SynthParam::{n}: writes nothing"));
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n"));
}

#[test]
fn ui_only_entries_are_still_used_and_really_unmapped() {
    let used = scanned();
    for (key, reason) in UI_ONLY {
        assert!(!reason.is_empty());
        assert!(
            used.contains(key),
            "{key} is no longer sent by the modern GUI: drop it"
        );
        for c in probe_commands() {
            if probe_key(&format!("{c:?}")) == key {
                let mut out = Vec::new();
                let known = map_command(&c, &mut out);
                assert!(
                    !(known && !out.is_empty()),
                    "{key} now writes a parameter: remove it from UI_ONLY"
                );
            }
        }
    }
}
