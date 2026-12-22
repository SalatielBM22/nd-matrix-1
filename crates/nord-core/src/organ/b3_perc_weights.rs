//! Opt-in firmware key weights of the B3 percussion partial (`--b3-percussion-weights`). Spec:
//! `docs/specs/organ-engine.md` section 3.4.3. Research:
//! `docs/research/organ-percussion-key-weights.md`.
//!
//! The image holds 128 keys x 2 harmonics (2nd, 3rd) of `u32` values (only the low byte is used).
//! The ARM percussion record sends `127 * value * 2^-19` into the window `DM 0x95241 + (n - 24)`,
//! `+ 7` for the 3rd harmonic, and the B3 processor `0x121E2B` scales the partial by it. Without
//! this option the partial takes the 4' weight of the captured drawbar rows. The table is read at
//! setup time from the user's own OS update file (D128); this module stores none of it.

use super::b3_perc_response::PercPath;
use super::OrganLayer;
use crate::dsp_image::{self, cache::ImageCache};
use crate::render_opts_wave::WAVE_TABLES_ENV;
use std::path::Path;
use std::sync::Arc;

/// Keys of the table.
const KEYS: usize = 128;
/// Harmonics of a row: 2nd, 3rd.
const HARMONICS: usize = 2;
const BYTES: usize = KEYS * HARMONICS * 4;

/// Weight of one table unit.
///
/// VERIFIED: `127 * 2^-19`; `value * unit` is bit exact with the 79 captured 2nd harmonic and 75
/// captured 3rd harmonic weights (`tests::the_image_table_reproduces_the_captured_weights`).
const UNIT: f32 = 127.0 / 524_288.0;

/// Words of the window `DM 0x95241 +` that a percussion key-down writes.
///
/// VERIFIED: keys 24..=102 (2nd) and 21..=95 (3rd) write a word, the other keys of 21..=108 write
/// none (`docs/research/organ-percussion-path.md`, run over 88 keys). ASSUMED: the same window
/// rule below key 21 and above key 108.
const WINDOW: std::ops::RangeInclusive<i32> = 0..=78;

/// `bank0_CODE` byte offsets of the table for OS v1.66 and v1.68.
///
/// VERIFIED: located in both images with identical content (fingerprint below).
const OFFSETS: [usize; 2] = [0x27_BC7C, 0x27_BFE4];
/// FNV-1a 64 of the block (a check value, not firmware content).
const TABLE_FNV: u64 = 0x238e_51d0_1963_b74f;

/// The firmware percussion key weights.
pub(super) struct B3PercWeights {
    values: Box<[u8]>,
    /// What the processor does to a weight on the way out (`b3_perc_response.rs`).
    path: PercPath,
}

// no derive: a debug dump must not print firmware table bytes
impl std::fmt::Debug for B3PercWeights {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("B3PercWeights")
    }
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

impl B3PercWeights {
    /// Builds a table from `values`, row major by key (`KEYS * HARMONICS` entries).
    pub(super) fn new(values: &[u8]) -> Self {
        assert_eq!(values.len(), KEYS * HARMONICS);
        Self {
            values: values.into(),
            path: PercPath::new(),
        }
    }

    /// The processor's path gain per ring word.
    #[inline]
    pub(super) fn path(&self) -> &PercPath {
        &self.path
    }

    /// Reads the table from an unpacked `bank0_CODE`.
    fn from_code(code: &[u8]) -> Result<Self, String> {
        for at in OFFSETS {
            let Some(block) = code.get(at..at + BYTES) else {
                continue;
            };
            if fnv1a64(block) == TABLE_FNV {
                let values: Vec<u8> = block.iter().step_by(4).copied().collect();
                return Ok(Self::new(&values));
            }
        }
        Err("B3 percussion key weight table not found (OS v1.66 and v1.68 are known)".into())
    }

    fn from_file(path: &Path) -> Result<Self, String> {
        Self::from_code(&dsp_image::bank0_code(path)?)
    }

    /// Weight of the percussion partial of `key` (clamped to 0..=127); 0 where the ARM writes no
    /// window word.
    #[inline]
    pub(super) fn weight(&self, key: i32, third: bool) -> f32 {
        let window = key - 24 + if third { 7 } else { 0 };
        if !WINDOW.contains(&window) {
            return 0.0;
        }
        let k = key.clamp(0, KEYS as i32 - 1) as usize;
        f32::from(self.values[k * HARMONICS + usize::from(third)]) * UNIT
    }
}

static CACHE: ImageCache<B3PercWeights> = ImageCache::new();

/// The table of the file `NS4_WAVE_TABLES` names; `Ok(None)` when it is unset.
pub(super) fn from_env() -> Result<Option<Arc<B3PercWeights>>, String> {
    CACHE.get(
        std::env::var(WAVE_TABLES_ENV).ok().as_deref(),
        B3PercWeights::from_file,
    )
}

/// Whether the table can be loaded: `Ok(false)` when `NS4_WAVE_TABLES` is unset, `Err` when it
/// names a file that cannot be used.
pub fn firmware_status() -> Result<bool, String> {
    from_env().map(|t| t.is_some())
}

impl OrganLayer {
    /// Switches the firmware percussion key weights on the B3 weight path
    /// (`--b3-percussion-weights`, default off). Without an OS update file the layer keeps the 4'
    /// column (D22). Setup-time call (reads the file).
    pub fn set_b3_percussion_weights(&mut self, on: bool) {
        let table = if on { self.parts.perc() } else { None };
        self.b3_weights.set_perc_weights(table);
    }

    /// Takes over the table of `old`: it is a run option, so Layer Init keeps it.
    pub(crate) fn keep_b3_percussion_weights(&mut self, old: &OrganLayer) {
        self.b3_weights
            .set_perc_weights(old.b3_weights.perc_weights().cloned());
    }

    /// `true` when the table is installed on this layer, whatever its model.
    pub fn b3_percussion_weights_loaded(&self) -> bool {
        self.b3_weights.perc_weights().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::organ::b3_perc_fw::{perc_key_weight, perc_third_weight};
    use crate::organ::types::NUM_TONEWHEELS;
    use crate::organ::ToneWheelSource;

    fn flat(second: u8, third: u8) -> B3PercWeights {
        let v: Vec<u8> = (0..KEYS * HARMONICS)
            .map(|i| if i % 2 == 0 { second } else { third })
            .collect();
        B3PercWeights::new(&v)
    }

    #[test]
    fn weight_reads_key_by_harmonic_inside_the_window() {
        let t = flat(100, 50);
        assert_eq!(t.weight(60, false), 100.0 * UNIT);
        assert_eq!(t.weight(60, true), 50.0 * UNIT);
        for (key, second, third) in [
            (16, false, false),
            (17, false, true),
            (23, false, true),
            (24, true, true),
            (95, true, true),
            (96, true, false),
            (102, true, false),
            (103, false, false),
            (-30, false, false),
            (300, false, false),
        ] {
            assert_eq!(t.weight(key, false) > 0.0, second, "2nd {key}");
            assert_eq!(t.weight(key, true) > 0.0, third, "3rd {key}");
        }
    }

    #[test]
    fn a_foreign_image_is_rejected() {
        assert!(B3PercWeights::from_code(&vec![0; 0x30_0000]).is_err());
        assert!(B3PercWeights::from_code(&[]).is_err());
    }

    /// Percussion partial of `note` alone (drawbars in), fed by a unit wheel bus.
    fn partial(table: Option<B3PercWeights>, note: u8, third: bool) -> f32 {
        let mut o = OrganLayer::new(48_000.0);
        o.tonewheel_source = ToneWheelSource::B3Wheels;
        o.percussion_enabled = true;
        o.percussion_soft = false;
        o.percussion_third_harmonic = third;
        o.drawbars = [0; 9];
        o.b3_weights.set_perc_weights(table.map(Arc::new));
        o.note_on(note);
        o.percussion_env = 1.0;
        o.sum_b3_weights(&[1.0; NUM_TONEWHEELS])
    }

    #[test]
    fn the_partial_follows_the_table_only_when_installed() {
        for third in [false, true] {
            // the same value in the table gives the same partial, twice the value twice as much
            let one = partial(Some(flat(60, 60)), 60, third);
            let two = partial(Some(flat(120, 120)), 60, third);
            assert!(one > 0.0 && (two / one - 2.0).abs() < 1e-5, "{one} {two}");
            assert_ne!(partial(None, 60, third), one);
        }
        // the harmonic picks its own column
        let t = || Some(flat(40, 80));
        let ratio = partial(t(), 60, true) / partial(t(), 60, false);
        assert!(ratio > 1.0, "{ratio}");
        // no window word: silent with the table, the 4' column sounds without it
        assert_eq!(partial(Some(flat(200, 200)), 108, false), 0.0);
        assert!(partial(None, 108, false) > 0.0);
    }

    #[test]
    fn layer_init_keeps_the_table_and_off_removes_it() {
        let mut old = OrganLayer::new(48_000.0);
        old.b3_weights.set_perc_weights(Some(Arc::new(flat(1, 1))));
        let mut o = OrganLayer::new(48_000.0);
        assert!(!o.b3_percussion_weights_loaded());
        o.keep_b3_percussion_weights(&old);
        assert!(o.b3_percussion_weights_loaded());
        o.set_b3_percussion_weights(false);
        assert!(!o.b3_percussion_weights_loaded());
    }

    /// Runs only where an OS update file or the unpacked image is present (local, never
    /// committed).
    #[test]
    fn the_image_table_reproduces_the_captured_weights() {
        let unpacked = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../target/fw_unpacked/bank0_CODE.bin"
        );
        let t = match from_env().expect("usable file") {
            Some(t) => t,
            None => {
                let Ok(code) = std::fs::read(unpacked) else {
                    return;
                };
                Arc::new(B3PercWeights::from_code(&code).expect("known image"))
            }
        };
        for key in 24..=102 {
            assert_eq!(t.weight(key, false), perc_key_weight(key), "2nd {key}");
        }
        for key in 21..=95 {
            assert_eq!(t.weight(key, true), perc_third_weight(key), "3rd {key}");
        }
    }
}
