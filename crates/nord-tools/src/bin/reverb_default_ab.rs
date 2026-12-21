//! `cargo run --release -p nord-tools --bin reverb_default_ab -- [--mix 0.299] [--listen-dir DIR]`
//!
//! Native firmware reverb (`--firmware-reverb`, D368) against the engine FDN (the default today)
//! and the firmware oracle, one row per type: T60 (whole and per octave band),
//! first echo, wet level and stereo width of the impulse response. `--listen-dir` also writes
//! an A/B pair of WAVs per type (`<type>_engine.wav`, `<type>_firmware.wav`: a held C major triad
//! through the chain). Nothing here reads firmware bytes. See `docs/research/reverb-default-fw.md`.
use nord_tools::reverb_default_check::{
    chain, chain_ir, measure, oracle_ir, Row, FW_FS, HOST_FS, IR_LEN, MODELS,
};
use nord_tools::wav_io::write_wav;
use std::path::PathBuf;

fn print_row(label: &str, r: &Row) {
    let bands: Vec<String> = r.bands_s.iter().map(|t| format!("{t:5.2}")).collect();
    println!(
        "{label:<22} T60 {:5.2} | bands {} | echo {:6.1} ms | wet {:6.1} dB | width {:.3}",
        r.t60_s,
        bands.join(" "),
        r.echo_ms,
        r.wet_db,
        r.width
    );
}

/// A C major triad of three sines with a 0.5 s gate and a 4 s total length.
fn chord() -> Vec<f32> {
    let n = (HOST_FS as usize) * 4;
    (0..n)
        .map(|i| {
            let t = i as f32 / HOST_FS as f32;
            let gate = if i < (HOST_FS as usize) / 2 { 1.0 } else { 0.0 };
            gate * 0.1
                * [261.63f32, 329.63, 392.0]
                    .iter()
                    .map(|f| (std::f32::consts::TAU * f * t).sin())
                    .sum::<f32>()
        })
        .collect()
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut mix = 1.0f32;
    let mut listen: Option<PathBuf> = None;
    let mut i = 0;
    while i < args.len() {
        match args[i].as_str() {
            "--mix" => mix = args[i + 1].parse().expect("mix"),
            "--listen-dir" => listen = Some(PathBuf::from(&args[i + 1])),
            other => {
                eprintln!("unknown arg: {other}");
                std::process::exit(2);
            }
        }
        i += 2;
    }
    println!("# impulse, mix {mix}, host {HOST_FS} Hz, oracle at {FW_FS} Hz");
    for (name, model, type0) in MODELS {
        for variation in [false, true] {
            for (label, engine) in [("engine", true), ("firmware", false)] {
                let mut fx = chain(engine, model, variation, mix);
                let (l, r) = chain_ir(&mut fx, IR_LEN);
                print_row(
                    &format!("{name}{} {label}", if variation { " v" } else { "" }),
                    &measure(&l, &r, HOST_FS),
                );
            }
            let (l, r) = oracle_ir(type0 + usize::from(variation), mix_to_ui(mix), IR_LEN);
            let o = measure(&l, &r, FW_FS);
            print_row(
                &format!("{name}{} oracle", if variation { " v" } else { "" }),
                &o,
            );
        }
    }
    if let Some(dir) = listen {
        std::fs::create_dir_all(&dir).expect("create dir");
        let dry = chord();
        for (name, model, _) in MODELS {
            for (label, engine) in [("engine", true), ("firmware", false)] {
                let mut fx = chain(engine, model, false, mix);
                let (mut l, mut r) = (Vec::new(), Vec::new());
                for &x in &dry {
                    let [a, b] = fx.process_frame([x, x]);
                    l.push(a);
                    r.push(b);
                }
                let peak = l.iter().chain(&r).fold(0.0f32, |m, v| m.max(v.abs()));
                let path = dir.join(format!("{}_{label}.wav", name.to_lowercase()));
                std::fs::write(&path, write_wav(&[l, r], HOST_FS as u32)).expect("write wav");
                println!("wrote {} (peak {peak:.3})", path.display());
            }
        }
    }
}

/// `kRvbAmt` UI word of an engine mix (`fw_map::unit_to_ui`).
fn mix_to_ui(mix: f32) -> f32 {
    nord_core::fx::fw_map::unit_to_ui(mix)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_chord_is_gated_after_half_a_second_and_four_seconds_long() {
        let c = chord();
        assert_eq!(c.len(), 4 * HOST_FS as usize);
        let gate = HOST_FS as usize / 2;
        assert!(c[..gate].iter().any(|v| v.abs() > 0.1));
        assert!(c[gate..].iter().all(|v| *v == 0.0));
        assert!(c.iter().all(|v| v.abs() <= 0.31));
    }

    #[test]
    fn the_mix_maps_to_the_127_step_amount_word() {
        assert_eq!(mix_to_ui(1.0), 127.0);
        assert!((mix_to_ui(0.29921) - 38.0).abs() < 0.01);
    }
}
