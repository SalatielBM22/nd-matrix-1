//! Per-bar line levels of the B3 wheels path against the LLE lane (drawbar sweep of
//! `docs/research/core-vs-lle-audio.md` section 7).

use super::{b3_note_hz, OrganLayer, OrganModel, ScannerMode, ToneWheelSource};

const FS: f64 = 43_402.343_75;

/// Level in dB of the line of `hz` in `x` (Hann window, strongest of 17 sub-bin offsets).
fn line_db(x: &[f32], hz: f64) -> f64 {
    let n = x.len();
    let win: Vec<f64> = (0..n)
        .map(|i| 0.5 - 0.5 * (std::f64::consts::TAU * i as f64 / n as f64).cos())
        .collect();
    let norm: f64 = win.iter().sum();
    let amp = (-8..=8)
        .map(|d| {
            let f = hz + f64::from(d) * 0.05 * FS / n as f64;
            let (mut re, mut im) = (0.0, 0.0);
            for (i, (&v, &w)) in x.iter().zip(&win).enumerate() {
                let a = std::f64::consts::TAU * f * i as f64 / FS;
                re += f64::from(v) * w * a.cos();
                im += f64::from(v) * w * a.sin();
            }
            2.0 * re.hypot(im) / norm
        })
        .fold(0.0, f64::max);
    20.0 * amp.max(1e-12).log10()
}

/// Line of bar `k` (the others 0, drawbar 8) of key 60, dB.
fn bar_db(k: usize, scanner: ScannerMode) -> f64 {
    let mut o = OrganLayer::new(FS as f32);
    o.model = OrganModel::B3;
    o.tonewheel_source = ToneWheelSource::B3Wheels;
    o.crosstalk_level = 0.0;
    o.percussion_enabled = false;
    o.rotary_enabled = false;
    o.key_click_enabled = false;
    o.scanner_mode = scanner;
    o.drawbars = [0; 9];
    o.drawbars[k] = 8;
    o.note_on(60);
    let x: Vec<f32> = (0..16_384 + 4_000).map(|_| o.render_frame()[0]).collect();
    // the wheel of bar k sounds note 60 + offset (16' 48, 5 1/3' 67, 8' 60, 4' 72, 79, 84, 88, 91,
    // 96): the wheel pitches are 12-TET-like, not the exact harmonics of the 8'
    let note = [48, 67, 60, 72, 79, 84, 88, 91, 96][k];
    line_db(&x[4_000..], b3_note_hz(note))
}

/// Level of each bar re the 16' bar of the LLE lane (`pno1`) for the same key and one bar at a
/// time, from the drawbar sweep of `docs/research/core-vs-lle-audio.md` section 7 (note 60,
/// volume 127; the 1 3/5', 1 1/3' and 1' bars at -14.8, -10.6 and -13.7 dB are not matched here,
/// the core reuses the 4' footage weight for them, ASSUMED in `b3_keys::footage_column`).
///
/// EMPIRICAL: one `lle_golden` run per program, `tools/drawbar_sweep_compare.py`, Hann
/// scalloping up to 1.4 dB.
const LLE_BAR_DB: [f64; 6] = [0.0, -3.4, -3.6, -5.4, -6.7, -7.6];

#[test]
fn without_the_scanner_the_b3_bars_follow_the_lle_lane_within_one_db() {
    let base = bar_db(0, ScannerMode::Off);
    for (k, want) in LLE_BAR_DB.iter().enumerate() {
        let got = bar_db(k, ScannerMode::Off) - base;
        assert!(
            (got - want).abs() < 1.0,
            "bar {k}: core {got:.1} dB, LLE {want} dB"
        );
    }
}

#[test]
fn the_c1_scanner_moves_the_bars_by_several_db_and_the_lle_lane_has_none() {
    // The firmware scanner stages hold zero coefficients in the LLE run (no ARM write to
    // `DM 0x95471..0x954E5`, `docs/research/b3-generator.md` s4), so the lane is the scanner-off
    // curve; the core with vibrato C1 on is up to 6 dB lower per bar (measured: 5 1/3' -1.6,
    // 4' -3.1, 2 2/3' -6.3, 2' -5.7 dB).
    let (off, c1) = (bar_db(0, ScannerMode::Off), bar_db(0, ScannerMode::C1));
    let moved = |k: usize| (bar_db(k, ScannerMode::C1) - c1) - (bar_db(k, ScannerMode::Off) - off);
    assert!(
        moved(4) < -4.0 && moved(5) < -4.0,
        "{} {}",
        moved(4),
        moved(5)
    );
}
