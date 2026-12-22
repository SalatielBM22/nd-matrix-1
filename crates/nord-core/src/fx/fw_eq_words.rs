//! Context words of the Amp EQ tone stack for one knob setting: the captured tables (default) or the
//! ARM's word laws (`firmware_fx.eq_word_laws`).
//!
//! The tables are `fw_map` (13 captured counts, linear between) and `fw_eq_tables` (mid gain at the
//! default frequency times mid frequency at gain 0, ASSUMED product form). A full capture of the
//! ARM (`tools/fx_eq_capture.py`) shows that the product form is up to 12.5 dB off when mid gain
//! and mid frequency are both away from default, and that every gain word follows a closed law
//! (`tools/fx_eq_law.py`, `docs/research/fx-eq-words.md` s9).

use super::fw_eq_tables as mid;
use super::fw_map::{tone_bass_smoother, tone_shelf_gain, tone_shelf_pole};

/// ASSUMED: per-call parameter smoother `k` (`0x3F7DA3C2`, `0.99078`, the FX smoothing constant).
const SMOOTH_K: f32 = f32::from_bits(0x3F7D_A3C2);

/// `(offset, word)` target pairs of one setting.
pub(super) type TargetWords = [(i32, f32); 8];

/// Signed tone count clamped to the knob's range.
fn count(counts: f32) -> f64 {
    f64::from(counts.clamp(-60.0, 60.0))
}

/// `Fb` of the boost shelf that a cut inverts: `10^(-c/80) - 1` for `c < 0`.
fn inverted_boost(c: f64) -> f64 {
    10f64.powf(-c / 80.0) - 1.0
}

/// Shelf gain word `F` / `A` (also the mid band's `D / C`): a cut is `10^(c/80) - 1` (0.25 dB per
/// count), a boost `10^(c 63 / (64 80)) - 1`.
///
/// VERIFIED: the 121 counts the ARM writes, within `4e-4` in the word (`tools/fx_eq_law.py`).
fn shelf_gain(counts: f32) -> f32 {
    let c = count(counts);
    let exp = if c < 0.0 { c } else { c * 63.0 / 64.0 };
    (10f64.powf(exp / 80.0) - 1.0) as f32
}

/// Treble pole word `E`. A boost keeps the word at 0; a cut is the inverse filter of the boost of
/// the same size: `-(p + k) / (1 + k)` with `p = -E(0)` and `k = Fb (1 + p) / 2`.
///
/// VERIFIED: 121 counts, within `3e-5` (same check).
fn shelf_pole(counts: f32) -> f32 {
    let c = count(counts);
    let e = tone_shelf_pole(0.0);
    if c >= 0.0 {
        return e;
    }
    let p = -f64::from(e);
    let k = inverted_boost(c) * (1.0 + p) / 2.0;
    (-(p + k) / (1.0 + k)) as f32
}

/// Bass smoother word. A boost keeps the word at 0; a cut is `a (1 + Fb) / (1 + Fb a / 2)`.
///
/// VERIFIED: 121 counts, within `4e-6` (same check).
fn bass_smoother(counts: f32) -> f32 {
    let c = count(counts);
    let word = tone_bass_smoother(0.0);
    if c >= 0.0 {
        return word;
    }
    let (a, fb) = (f64::from(word), inverted_boost(c));
    (a * (1.0 + fb) / (1.0 + fb * a / 2.0)) as f32
}

/// Mid words `(B, C)` at gain 0 for a frequency index: the table of `fw_eq_tables` plus the
/// captured default (index 64), so the default frequency is exact.
///
/// EMPIRICAL between the table indices (`ln` for `B`, linear for `C`): within 0.35 % and 1.05 % of
/// the 128 captured words.
fn freq_words(index: f32) -> (f32, f32) {
    let x = index.clamp(0.0, 127.0);
    if x <= 63.0 || x >= 79.0 {
        return mid::freq_words(x);
    }
    let (b64, c64, _) = mid::gain_words(0.0);
    let (x0, x1, (b0, c0), (b1, c1)) = if x < 64.0 {
        (63.0, 64.0, mid::freq_words(63.0), (b64, c64))
    } else {
        (64.0, 79.0, (b64, c64), mid::freq_words(79.0))
    };
    let t = (x - x0) / (x1 - x0);
    (
        (b0.ln() * (1.0 - t) + b1.ln() * t).exp(),
        c0 + t * (c1 - c0),
    )
}

/// `(B, C, D)` of gain `counts` over the gain-0 words `(bf, cf)`: `D = F C`; a boost keeps `bf` and
/// `cf`; a cut is the inverse filter of the boost: with `G = 1 + F` and
/// `r = 1 / sqrt(1 + bf cf (1/G - 1))`, `B = r bf` and `C = r cf / G`.
///
/// VERIFIED: 121 gain counts and the 4 x 4 gain by frequency grid, within 0.3 % in every word
/// (`tools/fx_eq_law.py`).
fn mid_law(bf: f32, cf: f32, counts: f32) -> (f32, f32, f32) {
    let f = shelf_gain(counts);
    if f >= 0.0 {
        return (bf, cf, f * cf);
    }
    let g = 1.0 + f;
    let r = 1.0 / (1.0 + bf * cf * (1.0 / g - 1.0)).sqrt();
    let c = r * cf / g;
    (r * bf, c, f * c)
}

/// The tone stack context words of a setting: `(offset, word)` target pairs, from the word laws
/// when `laws`, else from the captured tables.
pub(super) fn target_words(
    laws: bool,
    bass: f32,
    mid_counts: f32,
    treble: f32,
    freq: f32,
) -> TargetWords {
    let (a, e, f, smoother, (b, c, d)) = if laws {
        let (bf, cf) = freq_words(freq);
        (
            shelf_gain(bass),
            shelf_pole(treble),
            shelf_gain(treble),
            bass_smoother(bass),
            mid_law(bf, cf, mid_counts),
        )
    } else {
        (
            tone_shelf_gain(bass),
            tone_shelf_pole(treble),
            tone_shelf_gain(treble),
            tone_bass_smoother(bass),
            mid::words(mid_counts, freq),
        )
    };
    [
        (-0x20, a),
        (-0x1F, b),
        (-0x1C, e),
        (-0x1B, f),
        (-0x17, c),
        (-0x18, d),
        (-0x14, smoother),
        (-0x11, SMOOTH_K),
    ]
}

#[cfg(test)]
mod tests {
    use super::super::tests_fw_series as s;
    use super::*;

    /// Relative difference of a computed word from a captured one.
    fn off(got: f32, word: u32) -> f32 {
        (got / f32::from_bits(word) - 1.0).abs()
    }

    #[test]
    fn the_shelf_laws_give_the_captured_series() {
        for (name, series, law) in [
            ("F", &s::TONE_F, shelf_gain as fn(f32) -> f32),
            ("E", &s::TONE_E, shelf_pole),
            ("A", &s::TONE_A, shelf_gain),
            ("a", &s::TONE_BASS_A, bass_smoother),
        ] {
            for &(v, word) in series.iter() {
                let want = f32::from_bits(word);
                let got = law(v as f32);
                assert!((got - want).abs() < 4e-4, "{name} at {v}: {got} {want}");
            }
        }
    }

    /// Captured `(counts, index, B, C, D)`: single knob at the default frequency and joint points.
    #[test]
    fn the_mid_law_gives_the_captured_gain_and_joint_words() {
        for (counts, index, b, c, d) in [
            (-30.0, 64.0, 0x3E04_E7E8, 0x3FC0_178D, 0xBF5E_2CC4),
            (60.0, 64.0, 0x3E0D_16E8, 0x3F2B_FC18, 0x4040_5A26),
            (-60.0, 0.0, 0x3CE0_99C0, 0x4070_F715, 0xC046_1D58),
            (-60.0, 127.0, 0x3F02_09E2, 0x3FC5_B55D, 0xBFA2_8CDA),
        ] {
            let (bf, cf) = freq_words(index);
            let got = mid_law(bf, cf, counts);
            for (name, got, word) in [("B", got.0, b), ("C", got.1, c), ("D", got.2, d)] {
                assert!(off(got, word) < 3e-3, "{name} at {counts} {index}: {got}");
            }
        }
    }

    #[test]
    fn the_law_frequency_words_are_monotone_and_hit_the_default() {
        let (b64, c64, _) = mid::gain_words(0.0);
        let (b, c) = freq_words(64.0);
        assert!((b - b64).abs() < 1e-6 && c == c64, "{b} {c}");
        for i in 1..=127 {
            assert!(freq_words(i as f32).0 > freq_words(i as f32 - 1.0).0, "{i}");
        }
    }

    #[test]
    fn the_default_words_are_the_tables_and_the_laws_part_ways_on_joint_settings() {
        let table = target_words(false, -20.0, -60.0, 30.0, 127.0);
        assert_eq!(table[0].1, tone_shelf_gain(-20.0));
        assert_eq!(table[5].1, mid::words(-60.0, 127.0).2);
        let law = target_words(true, -20.0, -60.0, 30.0, 127.0);
        assert!(law[5].1 > 0.5 * table[5].1, "{} {}", law[5].1, table[5].1);
        assert_eq!(law.map(|w| w.0), table.map(|w| w.0), "same offsets");
    }
}
