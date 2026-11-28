//! Human-readable report text (fixed-width, fixed decimals, deterministic).

use super::report::{Report, SegmentReport};

fn opt(x: Option<f64>, unit: &str) -> String {
    x.map_or_else(|| "-".into(), |v| format!("{v:.1}{unit}"))
}

fn segment_line(s: &SegmentReport) -> String {
    format!(
        "  {:<14} {:>7.3}-{:<7.3}s rms {:+7.2} dB peak {:+7.2} dB null {:7.2} dB attack {} -> {} t60 {} -> {}{}",
        s.label,
        s.start_s,
        s.end_s,
        s.level.rms_diff_db,
        s.level.peak_diff_db,
        s.level.null_db,
        opt(s.ref_env.attack_ms, "ms"),
        opt(s.test_env.attack_ms, "ms"),
        opt(s.ref_env.t60_s, "s"),
        opt(s.test_env.t60_s, "s"),
        if s.gap { "  GAP" } else { "" }
    )
}

/// Multi-line report of one pair.
pub fn report(r: &Report) -> String {
    let mut o = String::new();
    let l = &r.level;
    o += &format!(
        "{}: {} ({}, worst {} x{:.2})\n",
        r.label,
        if r.verdict.pass { "PASS" } else { "FAIL" },
        r.status.name(),
        if r.verdict.worst_check.is_empty() {
            "-"
        } else {
            &r.verdict.worst_check
        },
        r.verdict.worst_ratio
    );
    if r.channel_count[0] != r.channel_count[1] {
        o += &format!(
            "  note: channel counts differ ({} vs {}), compared as the mean mix\n",
            r.channel_count[0], r.channel_count[1]
        );
    }
    o += &format!(
        "  frames: reference {} test {} compared {} (length diff {:.3} s), rate {} Hz\n",
        r.frames.ref_frames,
        r.frames.test_frames,
        r.frames.compared,
        r.frames.length_diff_s,
        r.rate
    );
    o += &format!(
        "  lag: {} frames ({:.3} ms), correlation {:.4}, ambiguity {:.3}{}\n",
        r.alignment.lag,
        r.alignment.lag_ms,
        r.alignment.correlation,
        r.alignment.ambiguity,
        if r.alignment.at_search_edge {
            ", AT SEARCH EDGE"
        } else {
            ""
        }
    );
    o +=
        &format!(
        "  level: rms {:+.2} dB (ref {:.2}, test {:.2}), peak {:+.2} dB, best gain {:+.2} dB{}\n",
        l.rms_diff_db, l.rms_ref_db, l.rms_test_db, l.peak_diff_db, l.best_gain_db,
        if l.inverted { " (inverted)" } else { "" }
    );
    o += &format!("  null depth: {:.2} dB\n", l.null_db);
    let sp = &r.spectrum;
    o += &match sp.worst {
        Some(i) => format!(
            "  spectrum: mean {:+.2} dB, mean abs {:.2} dB, worst {:+.2} dB at {:.0} Hz ({} bands)\n",
            sp.mean_diff_db, sp.mean_abs_db, sp.bands[i].diff_db, sp.bands[i].centre_hz, sp.bands.len()
        ),
        None => "  spectrum: no band above the floor\n".to_string(),
    };
    o += &format!(
        "  hygiene: non-finite {}/{}, denormals {}/{}, clipped {}/{} (reference/test)\n",
        r.hygiene.nonfinite[0],
        r.hygiene.nonfinite[1],
        r.hygiene.denormals[0],
        r.hygiene.denormals[1],
        r.hygiene.clipped[0],
        r.hygiene.clipped[1]
    );
    for (i, c) in r.channels.iter().enumerate() {
        o += &format!(
            "  channel {i}: rms {:+.2} dB, null {:.2} dB\n",
            c.rms_diff_db, c.null_db
        );
    }
    for s in &r.segments {
        o += &segment_line(s);
        o.push('\n');
    }
    for c in r.verdict.checks.iter().filter(|c| !c.pass) {
        o += &format!(
            "  FAILED {}: {:.3} {} (limit {:.3}, x{:.2})\n",
            c.name, c.value, c.unit, c.limit, c.ratio
        );
    }
    o
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_compare::support::{sig, synth};
    use crate::audio_compare::{compare::compare, Config};

    #[test]
    fn text_names_the_verdict_lag_and_failed_checks() {
        let r = compare(
            "pair",
            &sig(&[synth(8_000, 0, 0.5)]),
            &sig(&[synth(8_000, 5, 0.1)]),
            &[],
            &Config::default(),
        )
        .unwrap();
        let t = report(&r);
        assert!(t.starts_with("pair: FAIL (compared"), "{t}");
        assert!(t.contains("lag: 5 frames"));
        assert!(t.contains("FAILED rms_diff_db"));
        assert!(t.contains("segments") || t.contains(" all "));
        let same = compare(
            "same",
            &sig(&[synth(8_000, 0, 0.5)]),
            &sig(&[synth(8_000, 0, 0.5)]),
            &[],
            &Config::default(),
        )
        .unwrap();
        assert!(report(&same).starts_with("same: PASS (exact"));
        assert!(!report(&same).contains("channel counts differ"));
        let x = synth(4_000, 0, 0.5);
        let mixed = compare(
            "m",
            &sig(&[x.clone(), x.clone()]),
            &sig(&[x]),
            &[],
            &Config::default(),
        )
        .unwrap();
        assert!(report(&mixed)
            .contains("note: channel counts differ (2 vs 1), compared as the mean mix"));
    }
}
