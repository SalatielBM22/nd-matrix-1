//! Generic comparison of two audio renders (`audio_compare` binary, `docs/specs/audio-compare.md`).
//!
//! Inputs are two WAV files (float 32 or PCM 16, mono or stereo, same rate). The metrics are:
//! sample-accurate alignment by bounded cross-correlation ([`align`]), level difference and null
//! depth ([`level`]), per-band spectral error ([`spectrum`]), attack time and decay slope
//! ([`envelope`]) and a pass/fail [`verdict`] against thresholds ([`config`]). The metric path is
//! single-threaded with a fixed FFT size and window, so the numbers are reproducible on every
//! platform; numbers in the JSON are rounded ([`json`]). Nothing here knows about any instrument.

pub mod align;
pub mod batch;
pub mod cli;
pub mod compare;
pub mod config;
pub mod envelope;
pub mod files;
pub mod json;
pub mod level;
pub mod notes;
pub mod report;
pub mod segments;
pub mod signal;
pub mod spectrum;
#[cfg(test)]
mod support;
pub mod text;
pub mod verdict;

pub use compare::compare;
pub use config::{Config, Thresholds};
pub use notes::Note;
pub use report::Report;
pub use signal::Signal;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_public_surface_compares_two_signals() {
        let s = Signal::from_f32(&[vec![0.25, -0.25, 0.5, -0.5]], 8_000);
        let r = compare("x", &s, &s, &[], &Config::default()).unwrap();
        assert!(r.verdict.pass);
        assert_eq!(Thresholds::default().max_null_db, -20.0);
    }
}
