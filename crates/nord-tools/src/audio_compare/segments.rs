//! Per-note segments of an aligned pair: level, null and envelope of each time window.

use super::envelope::analyse;
use super::level::{self, LevelStats};
use super::notes::{frame_range, Note};
use super::report::SegmentReport;
use super::signal::{rms, SILENCE_AMP};

/// Label of the segment synthesised when no note list is given.
const WHOLE: &str = "all";

fn segment(
    label: &str,
    win: (f64, f64),
    r: &[f64],
    t: &[f64],
    rate: u32,
    implicit: bool,
) -> SegmentReport {
    let silent = |x: &[f64]| rms(x) <= SILENCE_AMP;
    SegmentReport {
        label: label.into(),
        start_s: win.0,
        end_s: win.1,
        frames: r.len(),
        level: if r.is_empty() {
            LevelStats::empty()
        } else {
            level::compare(r, t)
        },
        ref_env: analyse(r, rate),
        test_env: analyse(t, rate),
        gap: silent(r) != silent(t),
        implicit,
    }
}

/// Segments of the aligned ranges `r` and `t` (frame 0 is reference frame `start`).
///
/// With no notes one implicit whole-range segment is returned (envelope checks only).
pub fn build_segments(
    notes: &[Note],
    r: &[f64],
    t: &[f64],
    start: usize,
    rate: u32,
) -> Vec<SegmentReport> {
    if notes.is_empty() {
        return vec![segment(
            WHOLE,
            (0.0, r.len() as f64 / f64::from(rate)),
            r,
            t,
            rate,
            true,
        )];
    }
    notes
        .iter()
        .map(|n| {
            let (a, b) = frame_range(n, rate, start, r.len());
            segment(
                &n.label,
                (n.start_s, n.end_s),
                &r[a..b],
                &t[a..b],
                rate,
                false,
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio_compare::compare::compare;
    use crate::audio_compare::support::{sig, synth};
    use crate::audio_compare::Config;

    fn note(label: &str, a: f64, b: f64) -> Note {
        Note {
            label: label.into(),
            start_s: a,
            end_s: b,
        }
    }

    #[test]
    fn note_segments_report_their_own_level_and_envelope() {
        let n = 24_000;
        let r = synth(n, 0, 0.5);
        // The second note (1.5 s to 3 s) is 6 dB lower in the test.
        let mut t = r.clone();
        for v in &mut t[12_000..] {
            *v *= 0.5;
        }
        let notes = [
            Note {
                label: "a".into(),
                start_s: 0.0,
                end_s: 1.5,
            },
            Note {
                label: "b".into(),
                start_s: 1.5,
                end_s: 3.0,
            },
        ];
        let rep = compare("s", &sig(&[r]), &sig(&[t]), &notes, &Config::default()).unwrap();
        assert_eq!(rep.segments.len(), 2);
        assert!(rep.segments[0].level.rms_diff_db.abs() < 1e-9);
        assert!((rep.segments[1].level.rms_diff_db + 6.02).abs() < 0.1);
        assert!(rep
            .segments
            .iter()
            .all(|s| !s.implicit && s.frames == 12_000));
        let outside = [Note {
            label: "x".into(),
            start_s: 10.0,
            end_s: 11.0,
        }];
        let rep = compare(
            "o",
            &sig(&[synth(n, 0, 0.5)]),
            &sig(&[synth(n, 0, 0.5)]),
            &outside,
            &Config::default(),
        )
        .unwrap();
        assert!(rep
            .verdict
            .checks
            .iter()
            .any(|c| c.name == "x.segment_empty" && !c.pass));
    }

    #[test]
    fn without_notes_one_implicit_segment_covers_the_range() {
        let x: Vec<f64> = synth(8_000, 0, 0.5).iter().map(|v| f64::from(*v)).collect();
        let s = build_segments(&[], &x, &x, 0, 8_000);
        assert_eq!(s.len(), 1);
        assert!(s[0].implicit && s[0].frames == 8_000 && s[0].label == "all" && !s[0].gap);
        assert!((s[0].end_s - 1.0).abs() < 1e-12);
        let z = vec![0.0; 8_000];
        assert!(build_segments(&[note("n", 0.0, 1.0)], &x, &z, 0, 8_000)[0].gap);
    }
}
