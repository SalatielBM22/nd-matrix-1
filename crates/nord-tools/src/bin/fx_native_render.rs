//! Native render of one backup program on one held note, for the comparison with
//! `lle_engine_run --wav`: stereo WAV at the LLE host rate, optionally with every effect off.
//!
//! Usage: `cargo run --release -p nord-tools --bin fx_native_render -- <backup.ns4b>
//! <entry substring> <out.wav> [--dry] [--note N] [--velocity V] [--on S] [--off S] [--length S]
//! [--reverb-sharc-bounds]` (`FirmwareFx::reverb_sharc_bounds`)

use nord_core::cbin::{CbinFile, Ns4BackupArchive};
use nord_core::midi::MidiEvent;
use nord_core::render::{render_timeline, TimedEvent};
use nord_core::render_opts::FirmwareOptions;
use nord_tools::dry_program::{dry, summary};
use nord_tools::sweep_load::{build_engine_at, flag, load_sounds, PianoCache, SynthCache};
use nord_tools::wav_io::write_wav;
use std::collections::HashMap;
use std::fs::File;

/// VERIFIED: hardware audio rate the LLE host frames run at (`docs/research/lle-fx-routing.md`,
/// `lle-program-reverb.md`), here only so both WAVs share a time axis.
const RATE: f32 = 43_402.34;

/// The engine options: the default, plus the opt-ins named on the command line.
fn options(args: &[String]) -> FirmwareOptions {
    let mut o = FirmwareOptions::default();
    o.fx.reverb_sharc_bounds = args.iter().any(|a| a == "--reverb-sharc-bounds");
    o
}

/// Frame of `seconds` on the WAV time axis.
fn at(seconds: f32) -> usize {
    (seconds * RATE).round() as usize
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let [path, want, out, ..] = args.as_slice() else {
        return Err("usage: fx_native_render <backup.ns4b> <entry> <out.wav> [--dry]".into());
    };
    let number = |name: &str, default: f32| {
        flag(&args, name)
            .and_then(|v| v.parse().ok())
            .unwrap_or(default)
    };
    let archive = Ns4BackupArchive::open(path).map_err(|e| e.to_string())?;
    let mut file = File::open(path).map_err(|e| e.to_string())?;
    let name = archive
        .entries_with_ext(".ns4p")
        .iter()
        .map(|e| e.name.clone())
        .find(|n| n.contains(want.as_str()))
        .ok_or("no such program")?;
    let bytes = archive
        .read_entry(&mut file, &name)
        .map_err(|e| e.to_string())?;
    let mut prog = CbinFile::parse(&bytes)
        .and_then(|c| c.decode_program())
        .map_err(|e| e.to_string())?;
    let refs = archive.resolve_program_sounds(&prog);
    let (mut pianos, mut synths): (PianoCache, SynthCache) = (HashMap::new(), HashMap::new());
    load_sounds(&archive, &mut file, &refs, &mut pianos, &mut synths);
    if args.iter().any(|a| a == "--dry") {
        dry(&mut prog);
    }
    println!("{name} [{}]", summary(&mut prog));
    let mut engine = build_engine_at(RATE, &prog, &refs, &pianos, &synths, &options(&args));
    let note = number("--note", 60.0) as u8;
    let velocity = number("--velocity", 100.0) as u8;
    let events = [
        TimedEvent {
            frame: at(number("--on", 1000.0 / 24_000.0)),
            event: MidiEvent::NoteOn {
                channel: 0,
                note,
                velocity,
            },
        },
        TimedEvent {
            frame: at(number("--off", 7000.0 / 24_000.0)),
            event: MidiEvent::NoteOff {
                channel: 0,
                note,
                velocity: 0,
            },
        },
    ];
    let (l, r) = render_timeline(&mut engine, &events, at(number("--length", 0.5)));
    std::fs::write(out, write_wav(&[l, r], RATE as u32)).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_reverb_bounds_are_opt_in() {
        assert!(!options(&[]).fx.reverb_sharc_bounds);
        assert!(
            options(&["--reverb-sharc-bounds".into()])
                .fx
                .reverb_sharc_bounds
        );
    }

    #[test]
    fn seconds_map_to_host_frames() {
        assert_eq!(at(0.0), 0);
        assert_eq!(at(1.0), 43_402);
    }
}
