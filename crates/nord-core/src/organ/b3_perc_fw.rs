//! B3 percussion words the real ARM sends (second engine family `0xC00BF890` / `0xC00BE348`).
//!
//! Spec: `docs/specs/organ-engine.md` section 3.1.10. Research: `docs/research/organ-percussion-path.md`.
//! The real key-down of `Edt_Org_kModel = 0` with `Edt_Org_Preset_kB3PercEnable = 1` writes, besides
//! the nine drawbar items, one percussion item: a per-key weight into `DM 0x95241 + (n - 24)`, the
//! ring partial `DM 0xB3300 + fold(n - 24)` of the second harmonic voice record and
//! `DM 0xB44CB = 2 x weight`. The speed and level edits only change the coefficient block
//! `DM 0xB44B6 ..`. Nothing here is wired into the audio path (the native model keeps its
//! `ASSUMED` constants by default; `percussion_fw_env.rs` is the opt-in firmware law).

/// First and last key with a window word.
pub(super) const FIRST_KEY: i32 = 24;
pub(super) const LAST_KEY: i32 = 102;

/// IEEE bits of the percussion key weight of keys `24..=102` (index `n - 24`).
///
/// VERIFIED: first value written to `DM 0x95241 + (n - 24)` by the real ARM key-down of note `n`
/// (velocity 100, percussion on, default drawbars; `tools/arm_organ_perc.py`, table
/// `docs/research/data/organ-percussion-keys-compact.csv`, test `table_matches_the_derived_csv`).
/// Keys 21..=23 and 103..=108 write no word in the window.
pub(super) const KEY_WEIGHT_BITS: [u32; 79] = [
    0x3cbe8000, 0x3cbe8000, 0x3cbe8000, 0x3cbe8000, 0x3cbe8000, 0x3cbe8000, 0x3cbe8000, 0x3cbe8000,
    0x3cbe8000, 0x3cbe8000, 0x3cbe8000, 0x3cbe8000, 0x3cbe8000, 0x3cb88c00, 0x3cb88c00, 0x3cb49400,
    0x3cb49400, 0x3cc27800, 0x3cbe8000, 0x3cd84c00, 0x3cd45400, 0x3cd84c00, 0x3cdc4400, 0x3cdc4400,
    0x3ce82c00, 0x3d21ba00, 0x3d21ba00, 0x3d27ae00, 0x3d29aa00, 0x3d2aa800, 0x3d25b200, 0x3d319a00,
    0x3d28ac00, 0x3d25b200, 0x3d2aa800, 0x3d24b400, 0x3d1fbe00, 0x3d19ca00, 0x3d1ac800, 0x3d11da00,
    0x3d22b800, 0x3d19ca00, 0x3d2da200, 0x3d18cc00, 0x3d1fbe00, 0x3d1ac800, 0x3d1ac800, 0x3d1cc400,
    0x3d1dc200, 0x3d1ec000, 0x3d1ac800, 0x3ce82c00, 0x3cd84c00, 0x3d00fc00, 0x3cea2800, 0x3cee2000,
    0x3cec2400, 0x3ce63000, 0x3ce82c00, 0x3cec2400, 0x3cf41400, 0x3ce43400, 0x3cf41400, 0x3ce23800,
    0x3ce23800, 0x3cde4000, 0x3cfa0800, 0x3d0de200, 0x3d16d000, 0x3d05f200, 0x3cfe0000, 0x3d01fa00,
    0x3cfe0000, 0x3cfe0000, 0x3cfe0000, 0x3cfe0000, 0x3cfe0000, 0x3cfe0000, 0x3cfe0000,
];

/// Percussion key weight of `key` (the nearest end value outside `24..=102`, as `DM 0xB44CB` does).
pub(super) fn perc_key_weight(key: i32) -> f32 {
    let i = (key.clamp(FIRST_KEY, LAST_KEY) - FIRST_KEY) as usize;
    f32::from_bits(KEY_WEIGHT_BITS[i])
}

/// `DM 0xB44CB` of a key-down: twice the key weight (VERIFIED, all 88 keys of the CSV).
pub(super) fn perc_carrier(key: i32) -> f32 {
    2.0 * perc_key_weight(key)
}

/// Ring partial index `n - 24` folded into `0..=78` by octaves (`DM 0xB3300 +` index).
///
/// VERIFIED against `DM 0x95501` of every key 21..=108 in the CSV (21 -> 9, 103 -> 67).
pub(super) fn perc_ring_index(key: i32) -> i32 {
    let mut i = key - FIRST_KEY;
    while i < 0 {
        i += 12;
    }
    while i > 78 {
        i -= 12;
    }
    i
}

/// Coefficient block `(DM word, IEEE bits)` after the percussion edits.
///
/// VERIFIED (run, `tools/arm_organ_perc.py`): enable on, harmonic 0; `fast` is `kB3PercSpeed`,
/// `soft` is `kB3PercLevel`. Off: `0xB44C0 = 1.0` only (the other words keep the image values).
/// The roles (charge and decay affine maps, level, `0xB44EB` boost) are VERIFIED on the processor,
/// see `percussion_fw_env.rs` and `b3_bass_fw/perc_env_oracle.rs` (D465).
pub(super) fn perc_block(enabled: bool, fast: bool, soft: bool) -> Vec<(u32, u32)> {
    let mut out = Vec::new();
    for_each_perc_word(enabled, fast, soft, |word, value| out.push((word, value)));
    out
}

/// [`perc_block`] without a heap: `write` gets every word (safe on the audio path).
pub(super) fn for_each_perc_word(
    enabled: bool,
    fast: bool,
    soft: bool,
    mut write: impl FnMut(u32, u32),
) {
    if !enabled {
        write(0xB44C0, 0x3F80_0000);
        return;
    }
    let level = match (fast, soft) {
        (false, false) => 0x3EB2_3278,
        (true, false) => 0x3F01_3162,
        (false, true) => 0x3DA4_52F0,
        (true, true) => 0x3DEE_4510,
    };
    let (pole, offset) = if fast {
        (0x3F7F_FC10, 0xB866_8000)
    } else {
        (0x3F7F_FF58, 0xB7C0_0000)
    };
    for (word, value) in [
        (0xB44B6, 0x3F7F_C654),
        (0xB44BA, 0x3A69_4800),
        (0xB44B8, pole),
        (0xB44BC, offset),
        (0xB44BE, level),
        (0xB44C0, 0x3F33_3332),
        (0xB44EB, if soft { 0x3F80_0000 } else { 0 }),
    ] {
        write(word, value);
    }
}

/// First and last key with a 3rd harmonic window word.
pub(super) const THIRD_FIRST_KEY: i32 = 21;
pub(super) const THIRD_LAST_KEY: i32 = 95;

/// IEEE bits of the 3rd harmonic key weight of keys `21..=95`: `DM 0x95241 + (n - 24) + 7`.
///
/// VERIFIED: first value written by the real ARM key-down after `kB3PercHarmonic = 1` had settled
/// (300 ticks, the record update lands at about tick 230), `tools/arm_organ_perc.py --settings 2
/// --settle 300`, table `docs/research/data/organ-percussion-keys-3rd.csv`, test
/// `third_table_matches_the_derived_csv`. Keys 96..=108 write no window word.
pub(super) const THIRD_WEIGHT_BITS: [u32; 75] = [
    0x3d6e2000, 0x3d6e2000, 0x3d6e2000, 0x3d6e2000, 0x3d6e2000, 0x3d6e2000, 0x3d6e2000, 0x3d6e2000,
    0x3d6e2000, 0x3d6e2000, 0x3d6e2000, 0x3d6e2000, 0x3d6e2000, 0x3d6e2000, 0x3d6e2000, 0x3d6e2000,
    0x3d6c2400, 0x3d6c2400, 0x3d6c2400, 0x3d701c00, 0x3d613a00, 0x3d711a00, 0x3d6b2600, 0x3d701c00,
    0x3d7d0200, 0x3d770e00, 0x3d6d2200, 0x3d4e6000, 0x3d467000, 0x3d467000, 0x3d496a00, 0x3d447400,
    0x3d3d8200, 0x3d319a00, 0x3d319a00, 0x3d0ce400, 0x3d1ec000, 0x3d15d200, 0x3d28ac00, 0x3d15d200,
    0x3d1ac800, 0x3d16d000, 0x3d15d200, 0x3d19ca00, 0x3d18cc00, 0x3d1ac800, 0x3d14d400, 0x3d18cc00,
    0x3d0be600, 0x3d28ac00, 0x3d1bc600, 0x3d1ac800, 0x3d19ca00, 0x3d15d200, 0x3d14d400, 0x3cde4000,
    0x3cde4000, 0x3cd65000, 0x3cd45400, 0x3cde4000, 0x3ce03c00, 0x3cd84c00, 0x3cdc4400, 0x3ce82c00,
    0x3cfe0000, 0x3cc67000, 0x3cd65000, 0x3ca4b400, 0x3c9ec000, 0x3caea000, 0x3c98cc00, 0x3c90dc00,
    0x3ca8ac00, 0x3ca8ac00, 0x3caca400,
];

/// `DM 0xB44CB` of the 3rd harmonic for keys `21..=108` (2 x weight where a weight exists; from
/// key 96 the words `0x3d02f800` ...). VERIFIED, same source.
pub(super) const THIRD_CARRIER_BITS: [u32; 88] = [
    0x3dee2000, 0x3dee2000, 0x3dee2000, 0x3dee2000, 0x3dee2000, 0x3dee2000, 0x3dee2000, 0x3dee2000,
    0x3dee2000, 0x3dee2000, 0x3dee2000, 0x3dee2000, 0x3dee2000, 0x3dee2000, 0x3dee2000, 0x3dee2000,
    0x3dec2400, 0x3dec2400, 0x3dec2400, 0x3df01c00, 0x3de13a00, 0x3df11a00, 0x3deb2600, 0x3df01c00,
    0x3dfd0200, 0x3df70e00, 0x3ded2200, 0x3dce6000, 0x3dc67000, 0x3dc67000, 0x3dc96a00, 0x3dc47400,
    0x3dbd8200, 0x3db19a00, 0x3db19a00, 0x3d8ce400, 0x3d9ec000, 0x3d95d200, 0x3da8ac00, 0x3d95d200,
    0x3d9ac800, 0x3d96d000, 0x3d95d200, 0x3d99ca00, 0x3d98cc00, 0x3d9ac800, 0x3d94d400, 0x3d98cc00,
    0x3d8be600, 0x3da8ac00, 0x3d9bc600, 0x3d9ac800, 0x3d99ca00, 0x3d95d200, 0x3d94d400, 0x3d5e4000,
    0x3d5e4000, 0x3d565000, 0x3d545400, 0x3d5e4000, 0x3d603c00, 0x3d584c00, 0x3d5c4400, 0x3d682c00,
    0x3d7e0000, 0x3d467000, 0x3d565000, 0x3d24b400, 0x3d1ec000, 0x3d2ea000, 0x3d18cc00, 0x3d10dc00,
    0x3d28ac00, 0x3d28ac00, 0x3d2ca400, 0x3d02f800, 0x3d02f800, 0x3d02f800, 0x3d02f800, 0x3d02f800,
    0x3d02f800, 0x3d02f800, 0x3d02f800, 0x3d02f800, 0x3d02f800, 0x3d02f800, 0x3d02f800, 0x3d02f800,
];

/// 3rd harmonic key weight (0.0 outside `21..=95`).
pub(super) fn perc_third_weight(key: i32) -> f32 {
    if (THIRD_FIRST_KEY..=THIRD_LAST_KEY).contains(&key) {
        f32::from_bits(THIRD_WEIGHT_BITS[(key - THIRD_FIRST_KEY) as usize])
    } else {
        0.0
    }
}

/// `DM 0xB44CB` of the 3rd harmonic key-down (key clamped to `21..=108`).
pub(super) fn perc_third_carrier(key: i32) -> f32 {
    f32::from_bits(THIRD_CARRIER_BITS[(key.clamp(THIRD_FIRST_KEY, 108) - THIRD_FIRST_KEY) as usize])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn word(block: &[(u32, u32)], w: u32) -> f32 {
        f32::from_bits(block.iter().find(|x| x.0 == w).unwrap().1)
    }

    #[test]
    fn table_matches_the_derived_csv() {
        let csv = include_str!("../../../../docs/research/data/organ-percussion-keys-compact.csv");
        let mut seen = 0;
        for line in csv.lines().skip(1) {
            let f: Vec<&str> = line.split(',').collect();
            let key: i32 = f[0].parse().unwrap();
            let carrier = u32::from_str_radix(&f[3][2..], 16).unwrap();
            assert_eq!(perc_carrier(key).to_bits(), carrier, "carrier key {key}");
            let ring = u32::from_str_radix(&f[4][2..], 16).unwrap();
            assert_eq!(
                0xB3300 + perc_ring_index(key) as u32,
                ring,
                "ring key {key}"
            );
            if !f[2].is_empty() {
                let bits = u32::from_str_radix(&f[2][2..], 16).unwrap();
                assert_eq!(
                    KEY_WEIGHT_BITS[(key - FIRST_KEY) as usize],
                    bits,
                    "key {key}"
                );
                seen += 1;
            }
        }
        assert_eq!(seen, 79);
    }

    #[test]
    fn soft_and_fast_level_ratios_are_exact_constants() {
        let n = perc_block(true, false, false);
        let fast = perc_block(true, true, false);
        let soft = perc_block(true, false, true);
        assert!((word(&soft, 0xB44BE) / word(&n, 0xB44BE) - 0.230_537).abs() < 1e-5);
        assert!((word(&fast, 0xB44BE) / word(&n, 0xB44BE) - 1.45).abs() < 1e-5);
    }

    #[test]
    fn fast_pole_is_six_times_the_slow_step() {
        let slow = 1.0 - word(&perc_block(true, false, false), 0xB44B8);
        let fast = 1.0 - word(&perc_block(true, true, false), 0xB44B8);
        assert!((fast / slow - 6.0).abs() < 1e-3);
    }

    #[test]
    fn off_block_and_folds() {
        assert_eq!(perc_block(false, true, true), vec![(0xB44C0, 0x3F80_0000)]);
        assert_eq!(perc_ring_index(21), 9);
        assert_eq!(perc_ring_index(103), 67);
        assert_eq!(perc_carrier(10).to_bits(), perc_carrier(24).to_bits());
    }

    #[test]
    fn third_table_matches_the_derived_csv() {
        let csv = include_str!("../../../../docs/research/data/organ-percussion-keys-3rd.csv");
        let mut seen = 0;
        for line in csv.lines().skip(1) {
            let f: Vec<&str> = line.split(',').collect();
            let key: i32 = f[0].parse().unwrap();
            let carrier = u32::from_str_radix(&f[3][2..], 16).unwrap();
            assert_eq!(
                perc_third_carrier(key).to_bits(),
                carrier,
                "carrier key {key}"
            );
            let ring = u32::from_str_radix(&f[4][2..], 16).unwrap();
            assert_eq!(
                0xB3300 + perc_ring_index(key + 7) as u32,
                ring,
                "ring key {key}"
            );
            if !f[2].is_empty() {
                let bits = u32::from_str_radix(&f[2][2..], 16).unwrap();
                assert_eq!(perc_third_weight(key).to_bits(), bits, "key {key}");
                assert_eq!(perc_third_carrier(key), 2.0 * perc_third_weight(key));
                seen += 1;
            }
        }
        assert_eq!(seen, 75);
    }
}
