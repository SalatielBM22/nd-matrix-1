//! Tests of the B3 firmware stage against the oracle (`docs/research/data/b3-stage-lines.csv`).

use super::b3_bass_fw::{real_image, BassImage};
use super::b3_bass_stage::B3BassStage;

/// `(case, keys in press order, drawbars)` of the golden cases.
const CASES: [(&str, &[usize], [u8; 9]); 7] = [
    ("c60_64_67", &[60, 64, 67], [8, 8, 8, 0, 0, 0, 0, 0, 0]),
    ("c60", &[60], [8, 8, 8, 0, 0, 0, 0, 0, 0]),
    ("c72", &[72], [8, 8, 8, 0, 0, 0, 0, 0, 0]),
    (
        "c48_55_64_67",
        &[48, 55, 64, 67],
        [8, 8, 8, 0, 0, 0, 0, 0, 0],
    ),
    ("c36_60_84", &[36, 60, 84], [8, 8, 8, 0, 0, 0, 0, 0, 0]),
    ("d888888888", &[60, 64, 67], [8; 9]),
    ("d400000000", &[60, 64, 67], [4, 0, 0, 0, 0, 0, 0, 0, 0]),
];

const LINES: &str = include_str!("../../../../docs/research/data/b3-stage-lines.csv");
/// DSP frame rate of the line golden (`tools/organ_b3_fw_keys.py lines`).
const FS: f64 = 43_402.6;
const SKIP: usize = 1200;
const POINTS: usize = 8192;

/// `(hz, amplitude)` of the strongest oracle lines of `case`.
fn lines(case: &str) -> Vec<(f64, f32)> {
    LINES
        .lines()
        .skip(1)
        .map(|l| l.split(',').collect::<Vec<_>>())
        .filter(|f| f[0] == case)
        .map(|f| (f[1].parse().unwrap(), f[2].parse().unwrap()))
        .collect()
}

/// Peak bin of a Hann DFT of `x` within one bin of `hz`.
fn hann_line(x: &[f32], hz: f64) -> f32 {
    let n = x.len();
    let centre = (hz * n as f64 / FS).round() as i64;
    let win: f64 = (0..n).map(|i| hann(i, n)).sum();
    let bin = |k: i64| {
        let (mut re, mut im) = (0.0f64, 0.0f64);
        for (i, v) in x.iter().enumerate() {
            let a = std::f64::consts::TAU * k as f64 * i as f64 / n as f64;
            let w = f64::from(*v) * hann(i, n);
            re += w * a.cos();
            im -= w * a.sin();
        }
        2.0 * re.hypot(im) / win
    };
    (centre - 1..=centre + 1).map(bin).fold(0.0f64, f64::max) as f32
}

fn hann(i: usize, n: usize) -> f64 {
    0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos()
}

/// `(oracle hz, oracle amp, stage amp)` of the lines of `case` above 5% of its strongest.
fn line_pairs(image: &BassImage, case: usize) -> Vec<(f64, f32, f32)> {
    let (name, keys, drawbars) = CASES[case];
    let mut stage = B3BassStage::new_b3(image);
    stage.b3.as_mut().unwrap().set_drawbars(&drawbars);
    for &k in keys {
        stage.note_on(k, k as i32);
    }
    let got = stage.dsp_block(SKIP + POINTS);
    let x = &got[SKIP..SKIP + POINTS];
    let want = lines(name);
    let top = want.iter().fold(0.0f32, |m, l| m.max(l.1));
    want.iter()
        .filter(|l| l.1 > 0.05 * top)
        .map(|&(hz, a)| (hz, a, hann_line(x, hz)))
        .collect()
}

#[test]
fn every_oracle_line_of_the_seven_cases_matches_within_a_tenth_of_a_db() {
    let Some(image) = real_image() else { return };
    for (case, spec) in CASES.iter().enumerate() {
        let pairs = line_pairs(&image, case);
        assert!(pairs.len() >= 3, "{}: {} lines", spec.0, pairs.len());
        for (hz, want, got) in pairs {
            let db = 20.0 * (got / want).log10();
            assert!(db.abs() < 0.1, "{} {hz:.1} Hz: {db:.3} dB", spec.0);
        }
    }
}
