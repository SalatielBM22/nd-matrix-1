//! Orchestration: one reference and one test render in, one [`Report`] out.

use super::align::{find_lag, overlap};
use super::config::Config;
use super::level::{self, LevelStats};
use super::notes::Note;
use super::report::{AlignInfo, ChannelStats, Frames, Hygiene, Report, Status};
use super::segments::build_segments;
use super::signal::Signal;
use super::spectrum;
use super::verdict::{evaluate, Verdict};

/// Compares `test` against `reference`. Fails only on a sample-rate mismatch.
pub fn compare(
    label: &str,
    reference: &Signal,
    test: &Signal,
    notes: &[Note],
    cfg: &Config,
) -> Result<Report, String> {
    if reference.rate != test.rate {
        return Err(format!(
            "sample rates differ: reference {} Hz, test {} Hz",
            reference.rate, test.rate
        ));
    }
    let rate = reference.rate;
    let (rm, tm) = (reference.mono(), test.mono());
    let (rf, tf) = (reference.frames(), test.frames());
    let al = find_lag(&rm, &tm, cfg.search_lag, cfg.align_frames);
    let (start, frames) = overlap(rf, tf, al.lag);
    let tstart = (start as i64 + al.lag).max(0) as usize;
    let (r, t) = (&rm[start..start + frames], &tm[tstart..tstart + frames]);

    let exact = rf == tf
        && reference.channels.len() == test.channels.len()
        && reference.channels == test.channels;
    let (rs, ts) = (reference.is_silent(), test.is_silent());
    let status = match (exact, rs, ts) {
        (true, ..) => Status::Exact,
        (_, true, true) => Status::BothSilent,
        (_, false, true) => Status::GapTestSilent,
        (_, true, false) => Status::GapRefSilent,
        _ => Status::Compared,
    };

    let channels =
        if reference.channels.len() == test.channels.len() && reference.channels.len() > 1 {
            reference
                .channels
                .iter()
                .zip(&test.channels)
                .map(|(a, b)| {
                    let s = level::compare(&a[start..start + frames], &b[tstart..tstart + frames]);
                    ChannelStats {
                        rms_diff_db: s.rms_diff_db,
                        null_db: s.null_db,
                    }
                })
                .collect()
        } else {
            Vec::new()
        };

    let segments = build_segments(notes, r, t, start, rate);

    let mut report = Report {
        label: label.into(),
        rate,
        channel_count: [reference.channels.len(), test.channels.len()],
        status,
        frames: Frames {
            ref_frames: rf,
            test_frames: tf,
            compared: frames,
            ref_trimmed: rf - frames,
            test_trimmed: tf - frames,
            length_diff_s: rf.abs_diff(tf) as f64 / f64::from(rate),
        },
        hygiene: Hygiene {
            nonfinite: [reference.nonfinite, test.nonfinite],
            denormals: [reference.denormals, test.denormals],
            clipped: [reference.clipped, test.clipped],
        },
        alignment: AlignInfo {
            lag: al.lag,
            lag_ms: al.lag as f64 * 1000.0 / f64::from(rate),
            correlation: al.correlation,
            at_search_edge: al.at_search_edge,
            ambiguity: al.ambiguity,
            search_lag: cfg.search_lag,
        },
        level: if frames == 0 {
            LevelStats::empty()
        } else {
            level::compare(r, t)
        },
        channels,
        spectrum: spectrum::compare(r, t, rate, cfg.bands),
        segments,
        verdict: Verdict::default(),
    };
    report.verdict = evaluate(&report, &cfg.th);
    Ok(report)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_compare::signal::rms;
    use crate::audio_compare::support::{sig, sig1, synth, RATE};
    use crate::band_response::noise;

    #[test]
    fn known_gain_delay_and_noise_are_recovered() {
        let n = 16_000;
        let r = synth(n, 200, 0.5);
        let mut t = synth(n, 200 + 37, 0.25);
        for (v, e) in t.iter_mut().zip(noise(n, 3, 0.001)) {
            *v += e;
        }
        let rep = compare("p", &sig(&[r]), &sig(&[t]), &[], &Config::default()).unwrap();
        assert_eq!(rep.alignment.lag, 37);
        assert_eq!(rep.status, Status::Compared);
        assert!(
            (rep.level.rms_diff_db + 6.02).abs() < 0.2,
            "{}",
            rep.level.rms_diff_db
        );
        // The best gain is 2 (test is 6 dB down), so the noise (0.001 RMS) leaves a residual of
        // 0.002 RMS over the reference RMS.
        let expect = 20.0 * (0.002 / rms(&sig(&[synth(n, 200, 0.5)]).mono())).log10();
        assert!(
            (rep.level.null_db - expect).abs() < 1.0,
            "{} vs {expect}",
            rep.level.null_db
        );
        assert_eq!(rep.frames.compared, n - 37);
        assert_eq!((rep.frames.ref_trimmed, rep.frames.test_trimmed), (37, 37));
    }

    /// Hann-gated sine: aperiodic edges make the lag unique.
    fn gated_sine(n: usize, delay: usize, gain: f64, hz: f64) -> Vec<f32> {
        (0..n)
            .map(|i| {
                if i < delay || i >= delay + 8_000 {
                    return 0.0;
                }
                let k = (i - delay) as f64;
                let w = 0.5 - 0.5 * (std::f64::consts::TAU * k / 8_000.0).cos();
                (gain * w * (std::f64::consts::TAU * hz * k / f64::from(RATE)).sin()) as f32
            })
            .collect()
    }

    #[test]
    fn sine_with_known_gain_delay_and_noise_gives_the_known_metrics() {
        let n = 10_000;
        let r = gated_sine(n, 500, 0.8, 440.0);
        let mut t = gated_sine(n, 523, 0.4, 440.0);
        let noise_rms = 0.004f32;
        for (v, e) in t.iter_mut().zip(noise(n, 11, noise_rms)) {
            *v += e;
        }
        let rep = compare("sine", &sig1(&r), &sig(&[t]), &[], &Config::default()).unwrap();
        // Lag: exact. Level: the noise adds 0.004 RMS to a 0.4 * 0.61 (Hann gate) RMS over
        // 8000 of the 9977 compared frames, so the RMS difference is -6.02 dB within 0.1 dB.
        assert_eq!(rep.alignment.lag, 23);
        assert!(
            (rep.level.rms_diff_db + 6.02).abs() < 0.1,
            "{}",
            rep.level.rms_diff_db
        );
        // Null: best gain 2, residual = 2 * noise over all compared frames.
        let c = &r[..n - 23];
        let expect = 20.0
            * (2.0 * f64::from(noise_rms)
                / rms(&c.iter().map(|v| f64::from(*v)).collect::<Vec<_>>()))
            .log10();
        assert!(
            (rep.level.null_db - expect).abs() < 0.5,
            "{} vs {expect}",
            rep.level.null_db
        );
        assert!((rep.level.best_gain_db - 6.02).abs() < 0.1);
        assert!(rep.alignment.correlation > 0.99);
    }

    #[test]
    fn identical_renders_are_an_exact_match_and_pass() {
        let x = synth(8_000, 100, 0.5);
        let rep = compare("same", &sig1(&x), &sig(&[x]), &[], &Config::default()).unwrap();
        assert_eq!(rep.status, Status::Exact);
        assert_eq!(
            (rep.alignment.lag, rep.level.rms_diff_db, rep.level.null_db),
            (0, 0.0, -120.0)
        );
        assert_eq!(rep.spectrum.worst_abs_db(), 0.0);
        assert!(
            rep.verdict.pass && rep.verdict.worst_ratio < 1e-3,
            "{:?}",
            rep.verdict.worst_check
        );
    }

    #[test]
    fn silence_cases_are_finite_and_classified() {
        let z = vec![0.0f32; 4_000];
        let x = synth(4_000, 0, 0.5);
        let cfg = Config::default();
        let both = compare("b", &sig1(&z), &sig1(&z), &[], &cfg).unwrap();
        assert_eq!(both.status, Status::Exact);
        assert!(both.verdict.pass);
        let quiet: Vec<f32> = z.iter().map(|_| 1e-8).collect();
        let near = compare("n", &sig1(&z), &sig(&[quiet]), &[], &cfg).unwrap();
        assert_eq!(near.status, Status::BothSilent);
        assert!(near.verdict.pass);
        let gap = compare("g", &sig1(&x), &sig1(&z), &[], &cfg).unwrap();
        assert_eq!(gap.status, Status::GapTestSilent);
        assert!(!gap.verdict.pass && gap.verdict.worst_ratio.is_finite());
        let gap2 = compare("g", &sig(&[z]), &sig(&[x]), &[], &cfg).unwrap();
        assert_eq!(gap2.status, Status::GapRefSilent);
        assert_eq!(gap2.level.null_db, 120.0);
        assert!(!gap2.verdict.pass);
    }

    #[test]
    fn different_lengths_are_reported_and_trimmed() {
        let x = synth(10_000, 0, 0.5);
        let rep = compare(
            "l",
            &sig1(&x),
            &sig(&[x[..6_000].to_vec()]),
            &[],
            &Config::default(),
        )
        .unwrap();
        assert_eq!(rep.frames.compared, 6_000);
        assert_eq!(
            (rep.frames.ref_trimmed, rep.frames.test_trimmed),
            (4_000, 0)
        );
        assert!((rep.frames.length_diff_s - 0.5).abs() < 1e-12);
        assert!(rep
            .verdict
            .checks
            .iter()
            .any(|c| c.name == "length_diff_s" && !c.pass));
        let none = compare("e", &sig(&[x]), &sig(&[vec![]]), &[], &Config::default()).unwrap();
        assert_eq!(none.frames.compared, 0);
        assert!(!none.verdict.pass);
    }

    #[test]
    fn clipping_and_nonfinite_samples_fail_the_verdict() {
        let x = synth(4_000, 0, 0.5);
        let mut clipped = x.clone();
        clipped[100..110].fill(1.0);
        let rep = compare("c", &sig1(&x), &sig(&[clipped]), &[], &Config::default()).unwrap();
        assert_eq!(rep.hygiene.clipped, [0, 10]);
        assert!(rep
            .verdict
            .checks
            .iter()
            .any(|c| c.name == "extra_clipped_samples" && !c.pass));
        let mut bad = x.clone();
        bad[5] = f32::NAN;
        bad[6] = f32::MIN_POSITIVE / 8.0;
        let rep = compare("n", &sig(&[x]), &sig(&[bad]), &[], &Config::default()).unwrap();
        assert_eq!(
            (rep.hygiene.nonfinite, rep.hygiene.denormals),
            ([0, 1], [0, 1])
        );
        assert!(!rep.verdict.pass);
        assert!(rep.level.null_db.is_finite());
    }

    #[test]
    fn stereo_channels_are_scored_separately_and_mismatched_rates_fail() {
        let x = synth(8_000, 0, 0.5);
        let swapped = compare(
            "w",
            &sig(&[x.clone(), vec![0.0; 8_000]]),
            &sig(&[vec![0.0; 8_000], x.clone()]),
            &[],
            &Config::default(),
        )
        .unwrap();
        assert_eq!(swapped.channels.len(), 2);
        assert!(swapped.channels[0].rms_diff_db < -90.0 && swapped.channels[1].rms_diff_db > 90.0);
        assert!(!swapped.verdict.pass);
        let mono = compare(
            "m",
            &sig1(&x),
            &sig(&[x.clone(), x.clone()]),
            &[],
            &Config::default(),
        )
        .unwrap();
        assert!(mono.channels.is_empty());
        assert_eq!(mono.channel_count, [1, 2]);
        let err = compare(
            "r",
            &sig1(&x),
            &Signal::from_f32(&[x], 44_100),
            &[],
            &Config::default(),
        );
        assert!(err.unwrap_err().contains("sample rates differ"));
    }
}
