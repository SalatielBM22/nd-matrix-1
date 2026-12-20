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

/// Stimulus: note 60, velocity 100, held 12,000 frames, 24,000 frames rendered.
/// ASSUMED: the census stimulus of `tools/lle_parity_census.py` (note 60, velocity 100, the held
/// window of `lle_golden --scenario pno-key`, 12,000 ticks), so the WAV compares with the LLE `pno1`
/// lane of `organ-hf-gap.md`; the check is the `none` row of its table (-40.6 dB high band without
/// preroll, the census -40.5). A different note or velocity changes the harmonics and the click
/// energy and invalidates the reported deltas.
const NOTE: u8 = 60;
const VELOCITY: u8 = 100;
const HOLD: usize = 12_000;
const TOTAL: usize = 24_000;

/// Silent frames rendered before the note-on and dropped from the WAV, so a rack bypass set at
/// setup has finished its fade (240 frames at 48 kHz, 5 ms, from fully wet) before the note, for
/// every variant alike (CodeRabbit review of #983).
/// ASSUMED: 480 frames = twice the bypass fade; the check is `preroll_settles_the_rack_bypass`.
const PREROLL: usize = 480;

/// Renders the probe note after `preroll` silent frames and drops those frames; `main` calls it
/// with `PREROLL`, the test also with other values.
fn render_note(e: &mut Stage4Engine, preroll: usize, total: usize) -> (Vec<f32>, Vec<f32>) {
    let ev = |frame, event| TimedEvent { frame, event };
    let events = [
        ev(
            preroll,
            MidiEvent::NoteOn {
                channel: 0,
                note: NOTE,
                velocity: VELOCITY,
            },
        ),
        ev(
            preroll + HOLD,
            MidiEvent::NoteOff {
                channel: 0,
                note: NOTE,
                velocity: 0,
            },
        ),
    ];
    let (l, r) = render::render_timeline(e, &events, preroll + total);
    let cut = |x: &[f32]| x[preroll.min(x.len())..].to_vec();
    (cut(&l), cut(&r))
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
    let (l, r) = render_note(&mut engine, PREROLL, TOTAL);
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
    fn preroll_settles_the_rack_bypass() {
        // the bypass fade is 240 frames at 48 kHz; the probe preroll is twice that
        const { assert!(PREROLL >= 2 * 240) };
        // the probe path (`render_note`) with the bypass set at setup: the first frames of the
        // note equal those of a run with a much longer preroll (the fade is over), carry energy,
        // and differ from a run without preroll, where the fade still lets rack output through.
        // Later frames differ by the click noise phase, so only the first 90 are compared.
        let head = |pre: usize| {
            let mut e = Stage4Engine::new(RATE);
            apply(&mut e, &parse_off("fx").unwrap());
            render_note(&mut e, pre, 600).0[..90].to_vec()
        };
        let (probe, settled, none) = (head(PREROLL), head(4 * PREROLL), head(0));
        assert!(settled.iter().any(|v| v.abs() > 1e-4), "silent comparison");
        assert_eq!(probe, settled);
        assert_ne!(none, settled);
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
