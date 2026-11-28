//! Compares two renders (WAV, float 32 or PCM 16, same sample rate): lag, level, null depth,
//! spectral and envelope error, pass/fail. Single pair or `--batch manifest.json`.
//!
//! Usage: `cargo run --release -p nord-tools --bin audio_compare -- <reference.wav> <test.wav>`
//! (see `docs/specs/audio-compare.md`; the logic lives in `nord_tools::audio_compare`).

use nord_tools::audio_compare::cli::{parse_args, run, USAGE};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    let code = match parse_args(&args).and_then(|a| run(&a)) {
        Ok(c) => c,
        Err(e) => {
            eprintln!("audio_compare: {e}\n{USAGE}");
            2
        }
    };
    std::process::exit(code);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn usage_names_both_modes() {
        assert!(USAGE.contains("--batch") && USAGE.contains("<reference.wav>"));
    }
}
