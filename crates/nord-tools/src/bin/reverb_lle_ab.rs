//! `reverb_lle_ab --dry A0.wav --wet AMT.wav --type T --amount UI --release-s S`: the program reverb
//! of the LLE (`lle_golden --wav`, `kRvbAmt` 0 and `UI`) against `FwReverbMulti` fed the amount 0
//! render (`docs/research/reverb-lle-vs-port.md`). Prints wet levels per window and the decay.

use nord_tools::reverb_lle_ab::{
    decay_t60, level_db, port_render, send_word, wet_part, Stereo, PORT_LATENCY,
};
use nord_tools::wav_io::read_wav;

fn load(path: &str) -> Result<(Stereo, f64), String> {
    let (mut ch, rate) = read_wav(&std::fs::read(path).map_err(|e| format!("{path}: {e}"))?)?;
    if ch.len() < 2 {
        return Err(format!("{path}: want a stereo WAV"));
    }
    let r = ch.swap_remove(1);
    let l = ch.swap_remove(0);
    Ok(([l, r], f64::from(rate)))
}

fn run(args: &[String]) -> Result<(), String> {
    let opt = |name: &str| {
        args.iter()
            .position(|a| a == name)
            .and_then(|i| args.get(i + 1))
            .ok_or_else(|| format!("missing {name}"))
    };
    let num = |name: &str| -> Result<f64, String> {
        opt(name)?.parse().map_err(|e| format!("{name}: {e}"))
    };
    let (dry, rate) = load(opt("--dry")?)?;
    let (full, _) = load(opt("--wet")?)?;
    let ui = num("--amount")? as f32;
    let rvb_type = num("--type")? as usize;
    let release = num("--release-s")?;
    let end = dry[0].len().min(full[0].len()) as f64 / rate;
    let port = port_render(&dry, rvb_type, ui).ok_or("no multi-tap port for this type")?;
    let lle_wet = wet_part(&full, &dry, ui, 0);
    let port_wet = wet_part(&port, &dry, ui, PORT_LATENCY);
    println!(
        "# type {rvb_type} amount {ui} send {:.4} rate {rate} Hz release {release} s",
        send_word(ui)
    );
    println!("window_s      lle_wet_db  port_wet_db  lle_minus_port_db");
    let show = |x: Option<f64>| x.map_or("silent".into(), |v| format!("{v:.1}"));
    let mut t = 0.0;
    while t + 0.25 <= end {
        let a = level_db(&lle_wet, rate, t, t + 0.25);
        let b = level_db(&port_wet, rate, t, t + 0.25);
        let d = a.zip(b).map(|(a, b)| a - b);
        println!(
            "{t:5.2}-{:5.2}  {:>10}  {:>11}  {:>10}",
            t + 0.25,
            show(a),
            show(b),
            show(d)
        );
        t += 0.25;
    }
    for (name, x) in [("lle", &lle_wet), ("port", &port_wet)] {
        let held = level_db(x, rate, release - 1.0, release);
        let t60 = decay_t60(x, rate, release + 0.1, end, 0.1);
        println!(
            "{name}: held wet {} dB, T60 after release {} s",
            show(held),
            show(t60)
        );
    }
    Ok(())
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if let Err(e) = run(&args) {
        eprintln!("reverb_lle_ab: {e}");
        std::process::exit(2);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_missing_option_is_named() {
        assert_eq!(run(&[]), Err("missing --dry".into()));
        let args = ["--dry".to_string(), "/nonexistent.wav".to_string()];
        assert!(run(&args).unwrap_err().starts_with("/nonexistent.wav"));
    }
}
