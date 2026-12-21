//! Parameter fills of the firmware stages: the closed forms of [`super::fw_map`] written into the
//! context words of [`FwDelay`], [`FwCompressor`], [`FwAllpass`], [`FwAmpDrive`] and
//! [`FwToneStack2`]. Allocation free; every fill touches only the words its id owns, so the base
//! words installed by the type switch stay as the caller set them.

use super::fw_allpass::{ctx as ap, FwAllpass};
use super::fw_amp_drive::{ctx as drive, FwAmpDrive};
use super::fw_compressor::{ctx as cmp, FwCompressor};
use super::fw_delay::FwDelay;
use super::fw_map::{self as map, AllpassType};
use super::fw_tone_stack::FwToneStack2;

/// ASSUMED: slope word of the compressor context. The firmware's value is not captured
/// (`fx-contexts.md` s7); `0.05` keeps `excess * slope * 0.5` below 1 for the whole `kCmpAmt`
/// range (excess up to 37 log2 units), so the `FIX` stage never saturates. What would confirm it:
/// the Cmp base words of the type switch.
pub const CMP_SLOPE: f32 = 0.05;

/// VERIFIED: the compressor words the ARM and the routine never write, as the FX image row holds
/// them (core 1 row `I1 = 0xB0168`; the five rows of both cores are identical):
/// `SLOPE` pair `(0.75, 1.0)` at `c[-0x17]`, `REDUCTION_SCALE` `0x3C2AAAAA` (1/96) at `c[-0x15]`,
/// `TABLE1` `0x37800000` (2^-16) at `c[-0x14]`, `LOG_GAIN` `6.0` at `c[-0x0B]`. Read by
/// `tools/fx_compressor_row.py row` from `core1_sram.bin`; the ARM boot log writes no word at these
/// offsets in any of the ten instances (same script, `scan`) and the routine model (`fw_compressor`)
/// stores only `LEVEL`, `EXCESS` and `MAKEUP`; the oracle chain with these words and the port with
/// [`compressor_for_amount_row`] null each other (`docs/research/fx-compressor-row.md`).
pub const CMP_ROW_SLOPE: [f32; 2] = [0.75, 1.0];
/// VERIFIED (see [`CMP_ROW_SLOPE`]): `REDUCTION_SCALE` word `c[-0x15]`.
pub const CMP_ROW_REDUCTION_SCALE: u32 = 0x3C2A_AAAA;
/// VERIFIED (see [`CMP_ROW_SLOPE`]): `TABLE1` word `c[-0x14]`.
pub const CMP_ROW_TABLE1: u32 = 0x3780_0000;
/// VERIFIED (see [`CMP_ROW_SLOPE`]): `LOG_GAIN` `c[-0x0B]`.
pub const CMP_ROW_LOG_GAIN: f32 = 6.0;
/// VERIFIED (see [`CMP_ROW_SLOPE`]): `SMOOTH` word `c[-0x09]` (0.99078, the delay's `K`).
pub const CMP_ROW_SMOOTH: u32 = 0x3F7D_A3C2;

/// Sets `kDlyMix` and `kDlyFbkAmt` (UI values `0..=127`) on a delay context: send `c[-0x1B]`, dry
/// `c[4]`, feedback matrix diagonal `c[-0x1A]`, `c[-0x19]`. The delay time words are not touched
/// (undecoded, `fx-contexts.md` s5.1).
pub fn set_delay(stage: &mut FwDelay, mix: f32, feedback: f32) {
    stage.set_value(-0x1B, map::delay_send(mix));
    stage.set_value(4, map::delay_dry(mix));
    let fb = map::delay_feedback(feedback);
    stage.set_value(-0x1A, fb);
    stage.set_value(-0x19, fb);
}

/// Sets `kCmpAmt` (UI value `0..=127`) on a compressor context: makeup target `c[-0x1C]`,
/// threshold target `c[-0x1B]`. The smoothed makeup state `c[-0x1A]` and the threshold word
/// `c[-0x19]` start at their targets (`settle = true`, a static setting) or glide there with the
/// stage's smoother (`settle = false`, a live knob move).
pub fn set_compressor_amount(stage: &mut FwCompressor, amount: f32, settle: bool) {
    let (makeup, threshold) = (map::cmp_makeup(amount), map::cmp_threshold(amount));
    stage.set_value(cmp::MAKEUP_TARGET, makeup);
    stage.set_value(cmp::MAKEUP_TARGET + 1, threshold);
    if settle {
        stage.set_value(cmp::MAKEUP, makeup);
        stage.set_value(cmp::MAKEUP + 1, threshold);
        stage.set_value(cmp::THRESHOLD + 1, threshold);
    }
}

/// Sets `kCmpResponse` (`fast` = value 1) on a compressor context: the left words of the attack and
/// release pairs (`c[-0x20]`, `c[-0x1E]`); the right words are unchanged.
pub fn set_compressor_response(stage: &mut FwCompressor, fast: bool) {
    let i = usize::from(fast);
    stage.set_word(cmp::ATTACK, map::CMP_RESPONSE_ATTACK_WORDS[i]);
    stage.set_word(cmp::RELEASE, map::CMP_RESPONSE_RELEASE_WORDS[i]);
}

/// A compressor context for `kCmpAmt = amount` (UI `0..=127`): [`FwCompressor::new`] defaults, the
/// captured attack and release pairs, [`CMP_SLOPE`] and the amount words, settled.
pub fn compressor_for_amount(amount: f32) -> FwCompressor {
    let mut c = FwCompressor::new();
    for (pair, [l, r]) in [
        (cmp::ATTACK, map::CMP_ATTACK),
        (cmp::RELEASE, map::CMP_RELEASE),
    ] {
        c.set_value(pair, l);
        c.set_value(pair + 1, r);
    }
    c.set_pair(cmp::SLOPE, CMP_SLOPE);
    set_compressor_amount(&mut c, amount, true);
    c
}

/// [`compressor_for_amount`] with the firmware's own gain-law words ([`CMP_ROW_SLOPE`] and
/// friends) in place of the ASSUMED ones. The `kCmpAmt` words are unchanged.
pub fn compressor_for_amount_row(amount: f32) -> FwCompressor {
    let mut c = compressor_for_amount(amount);
    c.set_value(cmp::SLOPE, CMP_ROW_SLOPE[0]);
    c.set_value(cmp::SLOPE + 1, CMP_ROW_SLOPE[1]);
    c.set_word(cmp::REDUCTION_SCALE, CMP_ROW_REDUCTION_SCALE);
    c.set_word(cmp::TABLE1, CMP_ROW_TABLE1);
    c.set_value(cmp::LOG_GAIN, CMP_ROW_LOG_GAIN);
    c.set_word(cmp::SMOOTH, CMP_ROW_SMOOTH);
    c
}

/// Sets `kFx1RateClkDiv` (`rate` `0..=127`) and `kFx1Amt` (`amount` `0..=127`) on an all-pass
/// context of Fx1 type 2 or 3: phase increment `c[-0x20]`, wet and dry words.
pub fn set_allpass(stage: &mut FwAllpass, kind: AllpassType, rate: u32, amount: f32) {
    stage.set_word(ap::RATE, map::allpass_rate(rate));
    let wet_at = match kind {
        AllpassType::Two => ap::A_TARGET,
        AllpassType::Three => ap::RIGHT_LFO,
    };
    stage.set_value(wet_at, map::allpass_wet(amount));
    stage.set_value(ap::A_TARGET + 1, map::allpass_dry(amount));
}

/// Sets `kAmpDrive` (UI `0..=127`) on the Amp drive stage: the phase target `c[-0x20]`.
pub fn set_amp_drive(stage: &mut FwAmpDrive, amount: f32) {
    stage.set_value(drive::PHASE_TARGET, map::amp_drive_target(amount));
}

/// Sets `kAmpTreble` and `kAmpBass` (signed counts `-60..=60`) on the tone stack (`0x1243F4`):
/// treble `F` `c[-0x1B]` and `E` `c[-0x1C]`, bass `A` `c[-0x20]` and smoother `c[-0x14]`
/// (piano unit tables; the mid band words are not mapped).
pub fn set_tone_stack(stage: &mut FwToneStack2, treble: f32, bass: f32) {
    stage.set_value(-0x1B, map::tone_shelf_gain(treble));
    stage.set_value(-0x1C, map::tone_shelf_pole(treble));
    stage.set_value(-0x20, map::tone_shelf_gain(bass));
    stage.set_value(-0x14, map::tone_bass_smoother(bass));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn delay_fill_writes_the_four_words_and_leaves_the_rest() {
        let mut d = FwDelay::default();
        set_delay(&mut d, 127.0, 127.0);
        assert_eq!(d.value(-0x1B), 1.0);
        assert!(d.value(4) < 1e-3);
        assert_eq!((d.value(-0x1A), d.value(-0x19)), (1.0, 1.0));
        let nonzero = d.words().iter().filter(|w| **w != 0).count();
        assert_eq!(nonzero, 4, "send, dry (2.4e-4), feedback pair");
    }

    fn word(c: &FwCompressor, o: i32) -> f32 {
        f32::from_bits(c.words()[(o + 0x20) as usize])
    }

    #[test]
    fn the_response_constants_equal_the_committed_csv_rows() {
        let csv = include_str!("../../../../docs/research/data/fx-small-id-laws.csv");
        // header: id,name,layer,dm_word,where,dest,mode,v_lo,v_hi,values,kind,lin_err,exp_err,q16_only,words
        let words_of = |dm: &str| -> Vec<u32> {
            let row = csv
                .lines()
                .find(|l| {
                    let f: Vec<&str> = l.split(',').collect();
                    f.len() > 14 && f[1].ends_with("kCmpResponse") && f[3] == dm && f[6] == "q16"
                })
                .unwrap_or_else(|| panic!("no q16 row for {dm}"));
            let last = row.rsplit(',').next().unwrap();
            last.split_whitespace()
                .map(|w| u32::from_str_radix(w.trim_start_matches("0x"), 16).unwrap())
                .collect()
        };
        assert_eq!(words_of("0xb0148"), map::CMP_RESPONSE_ATTACK_WORDS);
        assert_eq!(words_of("0xb014a"), map::CMP_RESPONSE_RELEASE_WORDS);
    }

    #[test]
    fn the_response_words_are_the_captured_pairs_and_leave_the_right_words() {
        let mut c = compressor_for_amount_row(64.0);
        let right = (word(&c, cmp::ATTACK + 1), word(&c, cmp::RELEASE + 1));
        set_compressor_response(&mut c, false);
        assert!(
            (word(&c, cmp::ATTACK) - map::CMP_ATTACK[0]).abs() < 1e-6,
            "response 0 = the old 6 digit constant"
        );
        assert!((word(&c, cmp::RELEASE) - map::CMP_RELEASE[0]).abs() < 1e-7);
        set_compressor_response(&mut c, true);
        assert!((word(&c, cmp::ATTACK) - 0.022_777).abs() < 1e-5);
        assert!((word(&c, cmp::RELEASE) - 2.3014e-3).abs() < 1e-6);
        assert_eq!(
            (word(&c, cmp::ATTACK + 1), word(&c, cmp::RELEASE + 1)),
            right
        );
    }

    #[test]
    fn the_firmware_row_replaces_exactly_the_assumed_gain_law_words() {
        let (a, f) = (compressor_for_amount(64.0), compressor_for_amount_row(64.0));
        let diff: Vec<i32> = (-0x20..-6)
            .filter(|o| a.words()[(o + 0x20) as usize] != f.words()[(o + 0x20) as usize])
            .collect();
        // SLOPE pair (right word differs only if 1.0 != 0.05: both do), REDUCTION_SCALE, TABLE1,
        // LOG_GAIN, SMOOTH (0.9908 against the image word 0.99078).
        assert_eq!(diff, [-0x17, -0x16, -0x15, -0x14, -0x0B, -0x09]);
        assert_eq!(f.words()[(cmp::SLOPE + 0x20) as usize], 0.75f32.to_bits());
        assert_eq!(f.words()[(cmp::LOG_GAIN + 0x20) as usize], 6.0f32.to_bits());
        // the kCmpAmt words and the ARM pairs are the same
        for o in [
            cmp::MAKEUP_TARGET,
            cmp::THRESHOLD,
            cmp::ATTACK,
            cmp::RELEASE,
        ] {
            assert_eq!(
                a.words()[(o + 0x20) as usize],
                f.words()[(o + 0x20) as usize]
            );
        }
    }

    #[test]
    fn the_firmware_row_reduces_a_loud_block_by_its_own_law_not_the_assumed_one() {
        // amount 127: threshold -36, makeup 6.72. A 0.5 peak block is 35 log2 units above the
        // threshold: SLOPE 0.05 gives a reduction fraction of 0.875, SLOPE 0.75 saturates it.
        let run = |mut c: FwCompressor| {
            let mut out = 0.0f32;
            for _ in 0..400 {
                let mut b = [0.5f32; 8];
                c.process_block(&mut b);
                out = b[0];
            }
            out
        };
        let (assumed, firmware) = (
            run(compressor_for_amount(127.0)),
            run(compressor_for_amount_row(127.0)),
        );
        assert!(
            (assumed - firmware).abs() > 0.05 * assumed.max(firmware),
            "assumed {assumed}, firmware row {firmware}"
        );
    }

    #[test]
    fn compressor_amount_settles_or_glides() {
        let mut c = compressor_for_amount(127.0);
        assert!((f32::from_bits(c.words()[(cmp::MAKEUP + 0x20) as usize]) - 6.72).abs() < 1e-3);
        set_compressor_amount(&mut c, 0.0, false);
        let state = f32::from_bits(c.words()[(cmp::MAKEUP + 0x20) as usize]);
        assert!((state - 6.72).abs() < 1e-3, "state keeps gliding from 6.72");
        let target = f32::from_bits(c.words()[(cmp::MAKEUP_TARGET + 0x20) as usize]);
        assert_eq!(target, 1.0);
    }

    #[test]
    fn allpass_types_use_their_own_wet_word() {
        let mut two = FwAllpass::default();
        set_allpass(&mut two, AllpassType::Two, 10, 127.0);
        let mut three = FwAllpass::default();
        set_allpass(&mut three, AllpassType::Three, 10, 127.0);
        assert_eq!(two.value(ap::A_TARGET), 0.5);
        assert_eq!(three.value(ap::A_TARGET), 0.0);
        assert_eq!(three.value(ap::RIGHT_LFO), 0.5);
        assert_eq!(two.words()[0], 12_800 + 16_384 * 10);
    }

    #[test]
    fn drive_and_tone_fills_set_the_documented_words() {
        let mut d = FwAmpDrive::default();
        set_amp_drive(&mut d, 127.0);
        assert_eq!(d.value(drive::PHASE_TARGET), 1.0);
        let mut t = FwToneStack2::default();
        set_tone_stack(&mut t, 0.0, -60.0);
        assert_eq!(t.value(-0x1B), 0.0);
        assert!(t.value(-0x20) < -0.8);
        assert!(t.value(-0x14) > 0.07);
    }
}
