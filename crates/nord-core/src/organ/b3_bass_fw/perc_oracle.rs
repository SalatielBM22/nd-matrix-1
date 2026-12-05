//! Oracle render of the B3 percussion words (research `docs/research/organ-percussion-oracle.md`).
//!
//! The real ARM key-down words of note 60 ([organ-percussion-oracle-words.csv]) are applied to
//! the bit exact B3 processor `0x121E2B` (D286) with the percussion block of `b3_perc_fw`, and the
//! output of a percussion-on run is compared with the percussion-off run. Needs the user's OS
//! update file (`NS4_WAVE_TABLES`); the tests skip without it.

#![cfg(test)]

use super::{real_image, BassImage, Machine};
use crate::organ::b3_perc_fw::perc_block;

const WORDS: &str =
    include_str!("../../../../../docs/research/data/organ-percussion-oracle-words.csv");
const B3_INSTALL_DELTA: &str =
    include_str!("../../../../../docs/research/data/b3-fw-install-delta.csv");
/// VERIFIED (D266): two frames per call at 43,156 Hz.
pub(super) const FRAME_RATE: f64 = 43_156.0;

fn parse(s: &str) -> u32 {
    u32::from_str_radix(s.trim_start_matches("0x"), 16).unwrap()
}

/// `(dm_word, value)` of a case and phase of the words file, in message order.
pub(super) fn words(case: &str, phase: &str) -> Vec<(u32, u32)> {
    WORDS
        .lines()
        .skip(1)
        .map(|l| l.split(',').collect::<Vec<_>>())
        .filter(|f| f[0] == case && f[1] == phase)
        .map(|f| (parse(f[2]), parse(f[3])))
        .collect()
}

/// Output of `calls` calls (2 frames each, left sample only) after the block of
/// `(enabled, fast, soft)` and the key-down words of `case` (note 60).
pub(super) fn render(
    image: &BassImage,
    case: &str,
    block: (bool, bool, bool),
    calls: usize,
) -> Vec<f32> {
    let mut m = Machine::new();
    m.load_image(&image.csv);
    m.load_image(B3_INSTALL_DELTA);
    m.set_programs(Some(&image.gen), &image.b3);
    for (w, v) in perc_block(block.0, block.1, block.2) {
        m.wr(w, v);
    }
    for (w, v) in words(case, "on") {
        m.wr(w, v);
    }
    (0..calls).flat_map(|_| m.step()).collect()
}

/// RMS per window of `win` samples.
pub(super) fn envelope(x: &[f32], win: usize) -> Vec<f64> {
    x.chunks(win)
        .map(|c| (c.iter().map(|v| f64::from(*v).powi(2)).sum::<f64>() / c.len() as f64).sqrt())
        .collect()
}

/// Output of `render` with the percussion key weight (`0x95241 + n - 24 [+ 7]`) and the carrier
/// `0xB44CB` muted: the control run (same dry gain, same drawbar words).
pub(super) fn render_muted(
    image: &BassImage,
    case: &str,
    block: (bool, bool, bool),
    calls: usize,
    shift: u32,
) -> Vec<f32> {
    let mut m = Machine::new();
    m.load_image(&image.csv);
    m.load_image(B3_INSTALL_DELTA);
    m.set_programs(Some(&image.gen), &image.b3);
    for (w, v) in perc_block(block.0, block.1, block.2) {
        m.wr(w, v);
    }
    for (w, v) in words(case, "on") {
        let muted = w == 0x9_5241 + 36 + shift || w == 0xB_44CB;
        m.wr(w, if muted { 0 } else { v });
    }
    (0..calls).flat_map(|_| m.step()).collect()
}

const CALLS: usize = 3_000;

fn max_abs_diff(a: &[f32], b: &[f32]) -> f32 {
    a.iter()
        .zip(b)
        .map(|(x, y)| (x - y).abs())
        .fold(0.0, f32::max)
}

#[test]
fn the_percussion_block_does_not_reach_the_processor_output() {
    // VERIFIED (run): speed (fast), level (soft) and every word of `0xB44B6..0xB44BE` / `0xB44EB`
    // leave the output of `0x121E2B` bit identical; the consumer of the block is not in this routine.
    let Some(image) = real_image() else { return };
    let base = render(&image, "second", (true, false, false), CALLS);
    for blk in [(true, true, false), (true, false, true), (true, true, true)] {
        assert_eq!(
            max_abs_diff(&base, &render(&image, "second", blk, CALLS)),
            0.0,
            "{blk:?}"
        );
    }
}

#[test]
fn the_percussion_key_weight_and_carrier_do_not_reach_the_processor_output() {
    // VERIFIED (run): muting `DM 0x95241 + (n - 24) [+ 7]` and `0xB44CB` changes nothing, for the
    // 2nd and the 3rd harmonic key-down: the audible partial is not made by this routine.
    let Some(image) = real_image() else { return };
    let blk = (true, false, false);
    for (case, shift) in [("second", 0), ("third", 7)] {
        let on = render(&image, case, blk, CALLS);
        let muted = render_muted(&image, case, blk, CALLS, shift);
        assert_eq!(max_abs_diff(&on, &muted), 0.0, "{case}");
    }
}

#[test]
fn percussion_enable_scales_the_processor_output_by_the_dry_gain_0_7() {
    // VERIFIED (run): same key words, block disabled (`0xB44C0 = 1.0`) against enabled
    // (`0.7`): the output rms ratio is 0.700000 for every block variant.
    let Some(image) = real_image() else { return };
    let off = render(&image, "off_perc", (false, false, false), CALLS);
    let rms = |x: &[f32]| envelope(&x[x.len() / 2..], x.len() / 2)[0];
    for blk in [(true, false, false), (true, true, true)] {
        let on = render(&image, "off_perc", blk, CALLS);
        let ratio = rms(&on) / rms(&off);
        assert!((ratio - 0.7).abs() < 1e-5, "{blk:?} {ratio}");
    }
}

#[test]
fn percussion_item_words_change_the_output_only_through_the_drawbar_write_rule() {
    // VERIFIED (run): the 2nd and the 3rd harmonic key-down differ from the key-down without
    // percussion by the same small amount (peak 2.6e-3 of 4.5e-2), i.e. not by the harmonic.
    let Some(image) = real_image() else { return };
    let blk = (true, false, false);
    let none = render(&image, "off_perc", blk, CALLS);
    let d2 = max_abs_diff(&none, &render(&image, "second", blk, CALLS));
    let d3 = max_abs_diff(&none, &render(&image, "third", blk, CALLS));
    assert!(d2 > 1e-3 && d2 < 4e-3, "{d2}");
    assert_eq!(d2, d3);
}
