//! The five FM band tables (strip types 49..53), computed by the ported ARM generator.
//!
//! Evidence `docs/research/fm-banks-1-2.md` s1: the ARM strip apply `0xC01CE7D8` sends 361 float
//! words to `DM(0xE0900 .. 0xE0A68)` of core 2 for a pending type 49..53. No captured table is
//! tracked (D128): [`fm_table`] is [`fm_table_for`] at the default strip words.

use std::sync::OnceLock;

use super::generator::fm_table_for;

/// Table words per type (`0xE0900 .. 0xE0A68`).
pub const TABLE_WORDS: usize = 361;
/// First strip type with an FM table.
pub const FIRST_TYPE: u8 = 49;
/// Number of FM table types (49..=53).
pub const TYPES: usize = 5;
/// Word address of the first table word.
pub const TABLE_BASE: u32 = 0xE0900;
/// VERIFIED: default strip words `(+0xA4, +0xA8)` of the strip apply = run of the ARM harness
/// (`tools/synth_fm_tables.py capture`, `docs/research/fm-banks-1-2.md` s6), checked by
/// `default_tables_keep_the_fingerprint_of_the_arm_run`, 0 ulp on Linux x86_64.
const DEFAULT_WORDS: (u32, u32) = (0, 0x80000);

/// One type's table as raw words, indexed by `address - 0xE0900`.
pub type FmTable = [u32; TABLE_WORDS];

/// Default table of strip type `ty` (49..=53), built once.
pub fn fm_table(ty: u8) -> Option<&'static FmTable> {
    static TABLES: OnceLock<Option<Vec<FmTable>>> = OnceLock::new();
    let all = TABLES.get_or_init(|| {
        (FIRST_TYPE..FIRST_TYPE + TYPES as u8)
            .map(|t| fm_table_for(t, DEFAULT_WORDS.0, DEFAULT_WORDS.1))
            .collect()
    });
    all.as_ref()?.get(usize::from(ty.checked_sub(FIRST_TYPE)?))
}

/// Builds the five default tables (a heap allocation and about 2,000 `powf` calls) before the
/// first rendered sample: `fm_table` otherwise pays for it lazily on first use, which can land
/// inside the audio thread (CodeRabbit, PR #866; see [`super::prepare_fm`]).
pub fn prepare_fm_tables() {
    let _ = fm_table(FIRST_TYPE);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn five_tables_of_361_words_build_and_the_ramp_starts_as_on_the_arm() {
        for ty in FIRST_TYPE..FIRST_TYPE + TYPES as u8 {
            assert!(fm_table(ty).is_some());
        }
        assert_eq!(fm_table(49).unwrap()[0], 0x3e95_5555);
        assert_eq!(fm_table(49).unwrap()[1], 0x3e93_3333);
        assert!(fm_table(48).is_none() && fm_table(54).is_none());
    }

    /// FNV-1a (little endian bytes) of the 1,805 words of the ARM run, taken from the capture
    /// file this module replaced. The default words reach only `powf(2, e)` in `f64`, rounded to
    /// `f32`.
    #[test]
    fn default_tables_keep_the_fingerprint_of_the_arm_run() {
        let mut h = 0xcbf2_9ce4_8422_2325u64;
        for ty in FIRST_TYPE..FIRST_TYPE + TYPES as u8 {
            for b in fm_table(ty).unwrap().iter().flat_map(|w| w.to_le_bytes()) {
                h = (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3);
            }
        }
        assert_eq!(h, 0x377a_6a14_14e3_f69f);
    }

    #[test]
    fn ramp_of_type_49_falls_by_one_240th_per_word() {
        let t = fm_table(49).unwrap();
        let (a, b) = (f32::from_bits(t[0]), f32::from_bits(t[1]));
        assert!(((a - b) - 1.0 / 240.0).abs() < 1e-6);
    }
}
