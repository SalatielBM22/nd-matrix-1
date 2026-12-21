//! `reverb_lle_compare`: compare the firmware multi-tap reverb (`FirmwareFx::reverb`, bit-exact
//! against `sharc-fx` oracle) against the native FDN on identical dry inputs (impulse, held chord,
//! noise burst), reporting RT60 per band, early reflection times, spectral flatness, wet vs dry
//! level, and stereo width. Optionally writes listening WAVs (`--listen-dir DIR`) and measures an
//! external WAV (`--wav PATH`, e.g. `lle_golden --wav` output or a local hardware clip).
//!
//! Nothing here reads firmware bytes; external WAVs are local-only.

use nord_core::fx::{FirmwareFx, LayerFxChain, ReverbColor, ReverbModel};
use nord_tools::reverb_lle_metrics::{held_chord, measure_reverb, noise_burst, ReverbMetrics};
use nord_tools::wav_io::{read_wav, write_wav};
use std::path::PathBuf;

const FS: f64 = 48_000.0;
const IR_LEN: usize = 1 << 19; // ~10.9 s
const CHORD_LEN: usize = 48_000 * 4;
const CHORD_HOLD: usize = 48_000 / 2;
const BURST_LEN: usize = 48_000 * 4;
const BURST_GATE: usize = 48_000 / 20; // 50 ms

fn make_chain(fw: bool, model: ReverbModel, var: bool, mix: f32, fw_mix: bool) -> LayerFxChain {
    let mut fx = LayerFxChain::new_native(FS as f32);
    fx.firmware_fx = FirmwareFx {
        reverb: fw,
        reverb_mix: fw_mix,
        ..FirmwareFx::OFF
    };
    fx.reverb_model = model;
    fx.reverb_variation = var;
    fx.reverb_color = ReverbColor::Normal;
    fx.reverb_mix = mix;
    fx
}

fn render_stereo(fx: &mut LayerFxChain, dry: &[f32]) -> (Vec<f32>, Vec<f32>) {
    let mut l = Vec::with_capacity(dry.len());
    let mut r = Vec::with_capacity(dry.len());
    for &x in dry {
        let [yl, yr] = fx.process_frame([x, x]);
        l.push(yl);
        r.push(yr);
    }
    (l, r)
}

fn print_row(label: &str, m: &ReverbMetrics) {
    let bands: Vec<String> = m
        .rt60_bands_s
        .iter()
        .map(|t| {
            if t.is_finite() {
                format!("{t:5.2}")
            } else {
                "  nan".into()
            }
        })
        .collect();
    let peaks: Vec<String> = m.early_peaks_ms.iter().map(|t| format!("{t:.1}")).collect();
    let t60 = if m.t60_s.is_finite() {
        format!("{:5.2}", m.t60_s)
    } else {
        "  nan".into()
    };
    println!(
        "{label:<28} echo {:5.1} ms | T60 {t60} | [{}] | flat {:.3} | wet/dry {:6.1} dB | width {:.3} corr {:+.3} | rms {:6.1} pk {:6.1} | peaks [{}]",
        m.first_echo_ms,
        bands.join(" "),
        m.spectral_flatness,
        m.wet_vs_dry_db,
        m.stereo_width,
        m.lr_corr,
        m.rms_db,
        m.peak_db,
        peaks.join(",")
    );
}

fn measure_wav_file(path: &PathBuf) {
    let bytes = std::fs::read(path).expect("read wav");
    let (ch, rate) = read_wav(&bytes).expect("parse wav");
    let l = &ch[0];
    let r = ch.get(1).unwrap_or(l);
    let m = measure_reverb(l, r, l, f64::from(rate), 0);
    println!(
        "# WAV {} ({} Hz, {:.3} s)",
        path.display(),
        rate,
        l.len() as f64 / f64::from(rate)
    );
    print_row("wav", &m);
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut listen_dir: Option<PathBuf> = None;
    let mut mix = 1.0f32;
    let mut wav_paths: Vec<PathBuf> = Vec::new();
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--listen-dir" => {
                listen_dir = Some(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            "--mix" => {
                mix = args[i + 1].parse().expect("mix");
                i += 2;
            }
            "--wav" => {
                wav_paths.push(PathBuf::from(&args[i + 1]));
                i += 2;
            }
            other => {
                eprintln!("unknown arg: {other}");
                std::process::exit(2);
            }
        }
    }

    if let Some(dir) = &listen_dir {
        std::fs::create_dir_all(dir).expect("create listen dir");
    }

    let mut impulse = vec![0.0f32; IR_LEN];
    impulse[0] = 1.0;
    let chord = held_chord(CHORD_LEN, CHORD_HOLD, FS, 0.3);
    let burst = noise_burst(BURST_LEN, BURST_GATE, 1337, 0.2);

    let types = [
        (ReverbModel::Booth, false, "booth"),
        (ReverbModel::Booth, true, "booth_predelay"),
        (ReverbModel::Room, false, "room"),
        (ReverbModel::Room, true, "room_predelay"),
        (ReverbModel::Stage, false, "stage"),
        (ReverbModel::Hall, false, "hall"),
        (ReverbModel::Cathedral, false, "cathedral"),
        (ReverbModel::Cathedral, true, "cathedral_chorale"),
    ];

    println!("# mix={mix} FS={FS} bands=[60-250,250-500,500-1k,1-2k,2-4k,4-8k]");
    for (stim_name, dry, skip) in [
        ("impulse", &impulse[..], 64usize),
        ("chord", &chord[..], CHORD_HOLD + 64),
        ("burst", &burst[..], BURST_GATE + 64),
    ] {
        println!("\n## stimulus: {stim_name} (tail skip={skip})");
        for (model, var, name) in types {
            for (tag, fw, fw_mix) in [("fw_oracle", true, false), ("native_fdn", false, false)] {
                let mut fx = make_chain(fw, model, var, mix, fw_mix);
                let (l, r) = render_stereo(&mut fx, dry);
                let m = measure_reverb(&l, &r, dry, FS, skip);
                print_row(&format!("{name}:{tag}"), &m);
                if let Some(dir) = &listen_dir {
                    if stim_name == "chord" || stim_name == "impulse" {
                        let fname = format!("{name}_{stim_name}_{tag}_mix{mix:.3}.wav");
                        let bytes = write_wav(&[l, r], FS as u32);
                        std::fs::write(dir.join(fname), bytes).expect("write listen wav");
                    }
                }
            }
        }
    }

    for p in &wav_paths {
        measure_wav_file(p);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn make_chain_separates_fw_and_native_on_impulse() {
        let mut dry = vec![0.0f32; 4096];
        dry[0] = 1.0;
        let (fl, _) = render_stereo(
            &mut make_chain(true, ReverbModel::Hall, false, 1.0, false),
            &dry,
        );
        let (nl, _) = render_stereo(
            &mut make_chain(false, ReverbModel::Hall, false, 1.0, false),
            &dry,
        );
        assert_ne!(fl, nl);
        assert!(fl.iter().all(|v| v.is_finite()) && nl.iter().all(|v| v.is_finite()));
    }
}
