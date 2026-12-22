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
    stage.tables.set_drawbars(&drawbars);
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

/// The stage runs the generator it shares with the Bass stage as native equations (bit identical,
/// `b3_bass_fw::native::tests`); its own processor stays interpreted.
#[test]
fn the_b3_stage_is_built_with_the_native_generator() {
    let Some(image) = real_image() else { return };
    let stage = B3BassStage::new_b3(&image);
    assert_eq!(stage.machine().native_parts(), (true, false));
    assert_eq!(
        B3BassStage::new(&image).machine().native_parts(),
        (true, true)
    );
}

/// Line amplitude at `hz` of the layer render of `key` with `drawbars`, tail or stage.
fn layer_line(
    image: &BassImage,
    key: u8,
    drawbars: [u8; 9],
    hz: f64,
    stage: bool,
    percussion: bool,
) -> f32 {
    let mut o = super::OrganLayer::new(48_000.0);
    o.model = super::OrganModel::B3;
    o.tonewheel_source = super::ToneWheelSource::B3Wheels;
    o.rotary_enabled = false;
    o.drawbars = drawbars;
    o.percussion_enabled = percussion;
    if stage {
        o.set_b3_processor_with(true, Some(image));
    } else {
        o.set_b3_tail(true);
    }
    o.note_on(key);
    let x: Vec<f32> = (0..10_200)
        .map(|_| o.render_frame()[0])
        .skip(2000)
        .collect();
    let n = x.len();
    let c = (hz * n as f64 / 48_000.0).round() as i64;
    let w: f64 = (0..n).map(|i| hann(i, n)).sum();
    (c - 1..=c + 1)
        .map(|k| {
            let (mut re, mut im) = (0.0f64, 0.0f64);
            for (i, v) in x.iter().enumerate() {
                let a = std::f64::consts::TAU * k as f64 * i as f64 / n as f64;
                re += f64::from(*v) * hann(i, n) * a.cos();
                im -= f64::from(*v) * hann(i, n) * a.sin();
            }
            2.0 * re.hypot(im) / w
        })
        .fold(0.0, f64::max) as f32
}

/// EMPIRICAL: with no fitted gain the stage plays single keys within 0.8 dB of the legacy tail
/// path (the level the output law `K` was fitted on), with the percussion dry dip on or off (the
/// percussion partial has lines of its own). The former `STAGE_FIT = 1.76` (D291) made up for
/// key-down tables captured with the wrong gain (`docs/research/organ-keydown-gain.md`).
#[test]
fn the_layer_stage_sits_at_the_tail_level_within_one_db() {
    let Some(image) = real_image() else { return };
    for (key, drawbars, hz) in [
        (60u8, [8u8, 0, 0, 0, 0, 0, 0, 0, 0], 130.8),
        (60, [0, 0, 8, 0, 0, 0, 0, 0, 0], 261.6),
        (36, [0, 0, 8, 0, 0, 0, 0, 0, 0], 65.4),
        (84, [0, 0, 8, 0, 0, 0, 0, 0, 0], 1046.5),
    ] {
        for percussion in [false, true] {
            let tail = layer_line(&image, key, drawbars, hz, false, percussion);
            let stage = layer_line(&image, key, drawbars, hz, true, percussion);
            let db = 20.0 * (stage / tail).log10();
            assert!(
                db.abs() < 1.0,
                "key {key} {hz} Hz, percussion {percussion}: stage {stage:.5} tail {tail:.5} {db:.2} dB"
            );
        }
    }
}
