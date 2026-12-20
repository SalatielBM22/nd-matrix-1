//! `cargo run --release -p nord-tools --bin organ_hf_probe -- ENTRY BACKUP OUT.wav [--off LIST]`
//!
//! Renders one factory organ program (note 60, velocity 100, 24,000 frames, key held 12,000) with
//! stages of the native organ layer or its FX rack switched off one by one, so the energy above
//! 2 kHz of the product render can be attributed to a stage (`docs/research/organ-hf-gap.md`).
//! `LIST` is a comma list of `click`, `perc`, `crosstalk`, `rotary`, `fx`; `fx` bypasses every
//! layer rack. The other options are those of `ns4 render-patch` (`FirmwareOptions`), so the
//! product defaults apply with none given. Writes a 32-bit float stereo WAV at 48 kHz. No firmware byte is read.
use nord_core::engine::Stage4Engine;
use nord_core::midi::MidiEvent;
use nord_core::render::{self, TimedEvent};
use std::fs;

/// ASSUMED: probe render rate = the product rate of `ns4 render-patch` (`SAMPLE_RATE`, 48 kHz), so
/// the WAV compares with the census native renders without resampling. Check: the `off_none`
/// bands equal those of the census `B3_Old_Forest_def.wav` (`docs/research/organ-hf-gap.md` s2).
const RATE: f32 = 48_000.0;

/// Switches named in `--off`.
#[derive(Default, Debug, PartialEq)]
struct Off {
    click: bool,
    perc: bool,
    crosstalk: bool,
    rotary: bool,
    fx: bool,
}

fn parse_off(list: &str) -> Result<Off, String> {
    let mut o = Off::default();
    for item in list.split(',').filter(|s| !s.is_empty()) {
        match item {
            "click" => o.click = true,
            "perc" => o.perc = true,
            "crosstalk" => o.crosstalk = true,
            "rotary" => o.rotary = true,
            "fx" => o.fx = true,
            other => return Err(format!("unknown stage '{other}'")),
        }
    }
    Ok(o)
}

fn apply(e: &mut Stage4Engine, o: &Off) {
    for l in [&mut e.organ_a, &mut e.organ_b] {
        if o.click {
            l.key_click_enabled = false;
        }
        if o.perc {
            l.percussion_enabled = false;
        }
        if o.crosstalk {
            l.crosstalk_level = 0.0;
        }
        if o.rotary {
            l.rotary_enabled = false;
        }
    }
    if o.fx {
        for c in e.fx_chains.iter_mut() {
            c.bypass = true;
        }
    }
}

/// `--off LIST` of the command line; a trailing `--off` without a list is an error, not a baseline.
fn off_arg(args: &[String]) -> Result<Off, String> {
    match args.iter().position(|a| a == "--off") {
        Some(i) => parse_off(args.get(i + 1).ok_or("--off needs a stage list")?),
        None => Ok(Off::default()),
    }
}

fn main() -> Result<(), String> {
    let args: Vec<String> = std::env::args().collect();
    if args.len() < 4 {
        return Err(
            "usage: organ_hf_probe ENTRY BACKUP OUT.wav [--off click,perc,crosstalk,rotary,fx]"
                .into(),
        );
    }
    let off = off_arg(&args)?;
    let archive = nord_core::cbin::Ns4BackupArchive::open(&args[2]).map_err(|e| e.to_string())?;
    let mut file = fs::File::open(&args[2]).map_err(|e| e.to_string())?;
    let mut engine = Stage4Engine::new(RATE);
    engine
        .load_program_with_sounds_from_backup(&archive, &mut file, &args[1])
        .map_err(|e| e.to_string())?;
    nord_core::render_opts::FirmwareOptions::from_args(&args)?.apply_to(&mut engine);
    apply(&mut engine, &off);
    let ev = |frame, event| TimedEvent { frame, event };
    let events = [
        ev(
            0,
            MidiEvent::NoteOn {
                channel: 0,
                note: 60,
                velocity: 100,
            },
        ),
        ev(
            12_000,
            MidiEvent::NoteOff {
                channel: 0,
                note: 60,
                velocity: 0,
            },
        ),
    ];
    let (l, r) = render::render_timeline(&mut engine, &events, 24_000);
    fs::write(&args[3], render::encode_wav_f32_stereo(RATE as u32, &l, &r))
        .map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_off_names_each_stage() {
        let o = parse_off("click,fx").unwrap();
        assert!(o.click && o.fx && !o.perc && !o.rotary && !o.crosstalk);
        assert_eq!(parse_off("").unwrap(), Off::default());
        assert!(parse_off("bogus").is_err());
    }

    #[test]
    fn a_trailing_off_without_a_list_is_rejected() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert!(off_arg(&a(&["p", "e", "b", "o.wav", "--off"])).is_err());
        assert_eq!(
            off_arg(&a(&["p", "e", "b", "o.wav"])).unwrap(),
            Off::default()
        );
        assert!(
            off_arg(&a(&["p", "e", "b", "o", "--off", "fx"]))
                .unwrap()
                .fx
        );
    }

    #[test]
    fn apply_clears_the_named_layer_stages() {
        let mut e = Stage4Engine::new(RATE);
        apply(
            &mut e,
            &parse_off("click,perc,rotary,crosstalk,fx").unwrap(),
        );
        assert!(!e.organ_a.key_click_enabled && !e.organ_b.percussion_enabled);
        assert!(!e.organ_a.rotary_enabled && e.organ_b.crosstalk_level == 0.0);
        assert!(e.fx_chains.iter().all(|c| c.bypass));
    }
}
