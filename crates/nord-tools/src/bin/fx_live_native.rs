//! `cargo run --release -p nord-tools --bin fx_live_native -- FAMILY IN.wav OUT.wav [options]`
//!
//! Runs one FX family of the native engine (`nord_core::fx`) on a stereo WAV, the counterpart of
//! `sharc-fxlive` (the SHARC oracle running the firmware FX image on the same input). The
//! comparison is done by `tools/fx_oracle_live.py`; method and results:
//! `docs/research/fx-oracle-live.md`. Engine defaults are untouched (D22).
//!
//! ```text
//! FAMILY   reverb0   Spring reverb (kRvbType 0, or `--ty 1` the variation; FwReverb, 40-bit
//!                    registers) at amount words send 1 / dry 0 (--send S --dry D to change)
//!          chor4     Mod 2 CHOR (kFx2Type 4) through LayerFxChain with FirmwareFx::mod2
//!                    (--rate R --amount A, raw 0..127, default 64 64)
//!          mod1 / mod2  any firmware Mod 1 / Mod 2 port (`--ty N` = kFx1Type / kFx2Type,
//!                    `--rate R --amount A` raw 0..127; mod1 `--pass-frames 4` runs the RM / A-WAH /
//!                    WAH / PUMP routines on 4 frames per call like the live pass), the families of `tools/fx_vs_oracle.py`
//!                    mod1 / mod2 `--mod-call-rate` runs A-Pan, Tremolo and Mod 2 on 2 frames per call
//!                    (`FirmwareFx::mod_call_rate`, `tools/fx_mod_call_rate.py`)
//!          comp      firmware compressor (`kCmpAmt` `--amount` 0..127), `0x120630`; `--comp-row firmware`
//!                    uses the firmware's own gain-law words (D187) instead of the ASSUMED ones
//!          rvbm      firmware multi-tap reverb (`kRvbType` `--ty` 2..11 = Booth, Room, Stage, Hall,
//!                    Cathedral and their variations) at `--amount` 0..127 through `LayerFxChain`
//!          eq        firmware Amp EQ tone stack (`--bass N --mid N --treble N` counts -60..60, `--freq I`
//!                    index 0..127); `--frames 4` runs `0x124497` (the synth unit routine), `--frames 2`
//!                    (default) `0x1243F4` as the live 4-frame pass calls it once: frames 0 and 1 of
//!                    every 4 are filtered, 2 and 3 pass through (no chain latency)
//!          off       the same chain with Mod 2 off: must be the identity (self check)
//! ```
//! The chain runs at the firmware frame rate 43,402.34375 Hz so that no rate scaling applies.
use nord_core::fx::{
    FirmwareFx, FwReverb, LayerFxChain, Mod1Type, Mod2Type, ReverbColor, ReverbModel, EQ_FREQ_HZ,
};
use nord_tools::wav_io::{read_wav, write_wav};

/// DSP frame rate in Hz (`docs/research/dsp-frame-rate.md`).
const FRAME_RATE: f32 = 43_402.344;

/// Reads `--name value` as `T`, `default` when absent.
fn opt<T: std::str::FromStr>(args: &[String], name: &str, default: T) -> Result<T, String> {
    match args.iter().position(|a| a == name) {
        None => Ok(default),
        Some(i) => args
            .get(i + 1)
            .and_then(|v| v.parse().ok())
            .ok_or(format!("bad value for {name}")),
    }
}

/// The `eq` chain for the knob counts and mid index of `args`.
fn eq_chain(args: &[String], frames: usize) -> Result<LayerFxChain, String> {
    let mut fx = LayerFxChain::new_native(FRAME_RATE);
    fx.firmware_fx = FirmwareFx::OFF;
    fx.bypass_reverb = true;
    fx.firmware_fx.eq = true;
    fx.eq_frames = frames;
    // the engine's knob unit is 0.25 dB per count
    fx.eq_bass_db = opt(args, "--bass", 0.0f32)? * 0.25;
    fx.eq_mid_db = opt(args, "--mid", 0.0f32)? * 0.25;
    fx.eq_treble_db = opt(args, "--treble", 0.0f32)? * 0.25;
    let i: usize = opt(args, "--freq", 64usize)?;
    fx.eq_mid_freq_hz = *EQ_FREQ_HZ.get(i).ok_or(format!("no mid index {i}"))?;
    fx.eq_mid_freq_index = Some(i as u8);
    Ok(fx)
}

/// The 2-frame routine called once per 4-frame pass: the port filters frames 0 and 1 of every group
/// of four (its 2-frame latency removed), frames 2 and 3 stay dry.
fn eq_once_per_pass(fx: &mut LayerFxChain, l: &[f32], r: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let (mut ol, mut or) = (l.to_vec(), r.to_vec());
    let mut wet = Vec::with_capacity(l.len() / 2 + 2);
    for k in 0..l.len() / 4 {
        for n in [4 * k, 4 * k + 1] {
            wet.push(fx.process_frame([l[n], r[n]]));
        }
    }
    for _ in 0..2 {
        wet.push(fx.process_frame([0.0, 0.0]));
    }
    for (k, pair) in wet[2..].as_chunks::<2>().0.iter().enumerate() {
        for (j, f) in pair.iter().enumerate() {
            (ol[4 * k + j], or[4 * k + j]) = (f[0], f[1]);
        }
    }
    (ol, or)
}

/// Renders `family` over the stereo input.
fn render(
    family: &str,
    input: &[Vec<f32>],
    args: &[String],
) -> Result<(Vec<f32>, Vec<f32>), String> {
    let l = input.first().cloned().unwrap_or_default();
    let r = input.get(1).cloned().unwrap_or_else(|| l.clone());
    let n = l.len().min(r.len());
    let (mut ol, mut or) = (vec![0f32; n], vec![0f32; n]);
    match family {
        "reverb0" => {
            let (send, dry): (f32, f32) = (opt(args, "--send", 1.0)?, opt(args, "--dry", 0.0)?);
            let ty: usize = opt(args, "--ty", 0usize)?;
            if ty > 1 {
                return Err(format!("no Spring reverb type {ty}"));
            }
            let mut rv = FwReverb::new(ty);
            rv.set_amount_words(send, dry, true);
            for b in 0..n / 4 {
                let mut f: [[f32; 2]; 4] = std::array::from_fn(|k| [l[4 * b + k], r[4 * b + k]]);
                rv.process_block4(&mut f);
                for (k, fr) in f.iter().enumerate() {
                    (ol[4 * b + k], or[4 * b + k]) = (fr[0], fr[1]);
                }
            }
        }
        "eq" => match opt(args, "--frames", 2usize)? {
            2 => return Ok(eq_once_per_pass(&mut eq_chain(args, 2)?, &l[..n], &r[..n])),
            4 => {
                let mut fx = eq_chain(args, 4)?;
                for k in 0..n {
                    [ol[k], or[k]] = fx.process_frame([l[k], r[k]]);
                }
            }
            other => return Err(format!("no tone stack of {other} frames")),
        },
        "rvbm" => {
            let ty = opt(args, "--ty", 8u8)?;
            let mut fx = LayerFxChain::new_native(FRAME_RATE);
            fx.firmware_fx = FirmwareFx::OFF;
            fx.firmware_fx.reverb = true;
            fx.reverb_model = match ty {
                2 | 3 => ReverbModel::Booth,
                4 | 5 => ReverbModel::Room,
                6 | 7 => ReverbModel::Stage,
                8 | 9 => ReverbModel::Hall,
                10 | 11 => ReverbModel::Cathedral,
                _ => return Err(format!("no multi-tap reverb type {ty}")),
            };
            fx.reverb_variation = ty & 1 == 1;
            fx.reverb_color = ReverbColor::Normal;
            fx.reverb_mix = opt(args, "--amount", 127.0f32)? / 127.0;
            for k in 0..n {
                [ol[k], or[k]] = fx.process_frame([l[k], r[k]]);
            }
        }
        "comp" => {
            let mut fx = LayerFxChain::new_native(FRAME_RATE);
            fx.firmware_fx = FirmwareFx::OFF;
            fx.bypass_reverb = true;
            fx.firmware_fx.compressor = true;
            // `--comp-row firmware`: the firmware's own gain-law words (D187), else the ASSUMED ones.
            fx.firmware_fx.compressor_row =
                match opt(args, "--comp-row", "assumed".to_string())?.as_str() {
                    "firmware" => true,
                    "assumed" => false,
                    other => return Err(format!("bad --comp-row {other:?} (assumed|firmware)")),
                };
            fx.comp_enabled = true;
            fx.comp_amount = opt(args, "--amount", 64.0f32)? / 127.0;
            for k in 0..n {
                [ol[k], or[k]] = fx.process_frame([l[k], r[k]]);
            }
        }
        "mod1" => {
            let mut fx = LayerFxChain::new_native(FRAME_RATE);
            fx.firmware_fx = FirmwareFx::OFF;
            fx.bypass_reverb = true;
            fx.firmware_fx.mod1 = true;
            fx.firmware_fx.pump = true;
            fx.firmware_fx.mod_call_rate = args.iter().any(|a| a == "--mod-call-rate");
            fx.mod1_type = Mod1Type::Tremolo;
            fx.mod1_type_raw = Some(opt(args, "--ty", 2u8)?);
            fx.mod1_rate_raw = Some(opt(args, "--rate", 64u8)?);
            fx.mod1_rest_frames = opt(args, "--pass-frames", 2usize)?;
            fx.mod1_amount = opt(args, "--amount", 64.0f32)? / 127.0;
            // `--beats B` puts the PUMP on the Master Clock (division `B` beats, `N = 32 / B`) at
            // `--bpm` (default 120); `--pump-clock-law` runs the PNO accumulator word (D316, D365).
            let bpm = opt(args, "--bpm", 120.0f32)?;
            fx.mod1_sync_beats = args
                .iter()
                .any(|a| a == "--beats")
                .then(|| opt(args, "--beats", 1.0f32))
                .transpose()?;
            fx.firmware_fx.pump_clock_law = args.iter().any(|a| a == "--pump-clock-law");
            for k in 0..n {
                [ol[k], or[k]] = fx.process_frame_with_bpm([l[k], r[k]], bpm);
            }
        }
        "mod2" => {
            let mut fx = LayerFxChain::new_native(FRAME_RATE);
            fx.firmware_fx = FirmwareFx::OFF;
            fx.firmware_fx.mod_call_rate = args.iter().any(|a| a == "--mod-call-rate");
            fx.bypass_reverb = true;
            fx.firmware_fx.mod2 = true;
            fx.mod2_type = Mod2Type::Chorus;
            fx.mod2_type_raw = Some(opt(args, "--ty", 4u8)?);
            fx.mod2_rate_raw = Some(opt(args, "--rate", 64u8)?);
            fx.mod2_amount = opt(args, "--amount", 64.0f32)? / 127.0;
            for k in 0..n {
                [ol[k], or[k]] = fx.process_frame([l[k], r[k]]);
            }
        }
        "chor4" | "chor5" | "off" => {
            let mut fx = LayerFxChain::new_native(FRAME_RATE);
            fx.firmware_fx = FirmwareFx::OFF;
            fx.bypass_reverb = true;
            if family != "off" {
                fx.firmware_fx.mod2 = true;
                fx.mod2_type = Mod2Type::Chorus;
                fx.mod2_type_raw = Some(if family == "chor5" { 5 } else { 4 });
                fx.mod2_rate_raw = Some(opt(args, "--rate", 64u8)?);
                fx.mod2_amount = opt(args, "--amount", 64.0f32)? / 127.0;
                // `--ext40`: the CHOR variation on 40-bit registers (D358, opt-in)
                fx.firmware_fx.chorus_ext40 = args.iter().any(|a| a == "--ext40");
            }
            for k in 0..n {
                [ol[k], or[k]] = fx.process_frame([l[k], r[k]]);
            }
        }
        _ => return Err(format!("unknown family {family:?} (reverb0, chor4, off)")),
    }
    Ok((ol, or))
}

fn run(args: &[String]) -> Result<(), String> {
    let (family, inp, out) = match args {
        [f, i, o, ..] => (f.as_str(), i, o),
        _ => return Err("usage: fx_live_native FAMILY IN.wav OUT.wav [options]".into()),
    };
    let bytes = std::fs::read(inp).map_err(|e| format!("{inp}: {e}"))?;
    let (ch, rate) = read_wav(&bytes)?;
    let (l, r) = render(family, &ch, &args[3..])?;
    std::fs::write(out, write_wav(&[l, r], rate)).map_err(|e| format!("{out}: {e}"))
}

fn main() -> std::process::ExitCode {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match run(&args) {
        Ok(()) => std::process::ExitCode::SUCCESS,
        Err(e) => {
            eprintln!("{e}");
            std::process::ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sine(n: usize) -> Vec<Vec<f32>> {
        let l: Vec<f32> = (0..n).map(|i| 0.25 * (i as f32 * 0.07).sin()).collect();
        vec![l.clone(), l]
    }

    #[test]
    fn the_off_chain_is_the_identity_and_unknown_families_fail() {
        let x = sine(64);
        let (l, r) = render("off", &x, &[]).unwrap();
        assert_eq!((l, r), (x[0].clone(), x[1].clone()));
        assert!(render("nope", &x, &[]).is_err());
    }

    #[test]
    fn reverb_and_chorus_are_live_and_delayed_by_four_frames() {
        let x = sine(12_000);
        for fam in ["reverb0", "chor4"] {
            let (l, _) = render(fam, &x, &[]).unwrap();
            assert!(l[..4].iter().all(|v| *v == 0.0), "{fam}: 4 frames latency");
            assert!(
                l[6_000..].iter().any(|v| v.abs() > 1e-3),
                "{fam} is not silent"
            );
            assert!(l.iter().all(|v| v.is_finite()), "{fam}");
        }
    }

    #[test]
    fn generic_mod_families_are_live_for_every_wired_type() {
        let x = sine(12_000);
        for (fam, ty) in [
            ("mod1", "2"),
            ("mod1", "5"),
            ("mod1", "10"),
            ("mod2", "0"),
            ("mod2", "8"),
        ] {
            let a: Vec<String> = ["--ty", ty].iter().map(|s| s.to_string()).collect();
            let (l, _) = render(fam, &x, &a).unwrap();
            assert!(l.iter().all(|v| v.is_finite()), "{fam} {ty}");
            assert!(
                l[6_000..].iter().any(|v| v.abs() > 1e-3),
                "{fam} {ty} silent"
            );
        }
    }

    #[test]
    fn the_compressor_row_switch_changes_the_gain_law_and_rejects_garbage() {
        let loud: Vec<f32> = (0..12_000).map(|i| 0.6 * (i as f32 * 0.07).sin()).collect();
        let x = vec![loud.clone(), loud];
        let args = |row: &str| -> Vec<String> {
            ["--amount", "127", "--comp-row", row]
                .iter()
                .map(|s| s.to_string())
                .collect()
        };
        let peak = |row: &str| {
            let (l, _) = render("comp", &x, &args(row)).unwrap();
            l[8_000..].iter().fold(0f32, |m, v| m.max(v.abs()))
        };
        let (assumed, firmware) = (peak("assumed"), peak("firmware"));
        assert!(
            (assumed - firmware).abs() > 0.02 * assumed,
            "assumed {assumed} firmware {firmware}"
        );
        assert!(render("comp", &x, &args("nope")).is_err());
    }

    #[test]
    fn the_eq_family_runs_both_routines_and_leaves_half_of_each_pass_dry_for_the_short_one() {
        let x = sine(1200);
        let args = |f: &str| -> Vec<String> {
            ["--frames", f, "--treble", "48", "--freq", "64"]
                .iter()
                .map(|s| s.to_string())
                .collect()
        };
        let (two, _) = render("eq", &x, &args("2")).unwrap();
        let (four, _) = render("eq", &x, &args("4")).unwrap();
        for k in (2..1200).step_by(4) {
            assert_eq!(
                (two[k], two[k + 1]),
                (x[0][k], x[0][k + 1]),
                "dry frames {k}"
            );
        }
        assert!(two[0..]
            .iter()
            .zip(&x[0])
            .any(|(a, b)| (a - b).abs() > 1e-3));
        assert_eq!(&four[..4], &[0.0; 4], "4 frames latency");
        assert!(four[600..].iter().any(|v| v.abs() > 1e-3));
        assert!(render("eq", &x, &args("3")).is_err());
        let bad: Vec<String> = ["--freq", "200"].iter().map(|s| s.to_string()).collect();
        assert!(render("eq", &x, &bad).is_err());
    }

    #[test]
    fn reverb0_ty_selects_the_spring_variation() {
        let mut x = vec![vec![0f32; 40_000]; 2];
        x[0][0] = 0.5;
        x[1][0] = 0.5;
        let ty = |t: &str| {
            let a: Vec<String> = ["--ty", t].iter().map(|s| s.to_string()).collect();
            render("reverb0", &x, &a).map(|(l, _)| l)
        };
        assert_ne!(ty("0").unwrap(), ty("1").unwrap());
        assert!(ty("2").is_err());
    }

    #[test]
    fn options_parse_and_reject_garbage() {
        let a: Vec<String> = ["--send", "0.5"].iter().map(|s| s.to_string()).collect();
        assert_eq!(opt(&a, "--send", 1.0f32), Ok(0.5));
        assert_eq!(opt(&a, "--dry", 0.25f32), Ok(0.25));
        let bad: Vec<String> = ["--send", "x"].iter().map(|s| s.to_string()).collect();
        assert!(opt(&bad, "--send", 1.0f32).is_err());
        assert!(run(&[]).is_err());
    }
}
