//! Firmware key weights of the B3 drawbar path: the per-key, per-footage taper of the ARM
//! key-down (`--b3-key-weights`; on by default wherever `NS4_WAVE_TABLES` names an OS update
//! file, D1158). Spec: `docs/specs/organ-engine.md` section 3.1.6. Research:
//! `docs/research/organ-key-taper.md`.
//!
//! The image holds 128 keys x 9 footages of `u32` values (only the low byte is used). The weight
//! the ARM sends is `d7 * value * 2^-19`, with `d7` the drawbar curve value (127 at 8). Without
//! this option the engine interpolates the 24 captured keys of four footages and scales the 4'
//! column for the other five ([`super::b3_keys`]). The table is read at setup time from the
//! user's own OS update file (D128); nothing of it is stored here. Percussion has its own table
//! (`b3_perc_weights.rs`).

use super::OrganLayer;
use crate::dsp_image::{self, cache::ImageCache};
use crate::render_opts_wave::WAVE_TABLES_ENV;
use std::path::Path;
use std::sync::Arc;

/// Keys of the table.
pub const KEYS: usize = 128;
/// Footages of a row, 16' to 1'.
pub const FOOTAGES: usize = 9;
const BYTES: usize = KEYS * FOOTAGES * 4;

/// Weight of one table unit with the drawbar at 8 (`d7 = 127`).
///
/// VERIFIED: `127 * 2^-19`; `value * unit` equals the captured writes of the four captured
/// footages at 24 keys (`tests::the_image_table_reproduces_the_captured_weights`) and the
/// LLE weights of the other five at keys 60, 72, 84 (`docs/research/core-vs-lle-audio.md` s8).
const UNIT: f32 = 127.0 / 524_288.0;

/// `bank0_CODE` byte offsets of the table for OS v1.66 and v1.68.
///
/// VERIFIED: located in both images, content identical (fingerprint below); v1.66 holds a literal
/// pointer to it at `0xC00227A8`.
const OFFSETS: [usize; 2] = [0x28_09DC, 0x28_0D44];
/// FNV-1a 64 of the block (a check value, not firmware content).
const TABLE_FNV: u64 = 0x99f0_e638_465a_178c;

/// The firmware key taper.
pub struct B3KeyTaper {
    values: Box<[u8]>,
}

// no derive: a debug dump must not print firmware table bytes
impl std::fmt::Debug for B3KeyTaper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("B3KeyTaper")
    }
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

impl B3KeyTaper {
    /// Builds a taper from `values`, row major by key (`KEYS * FOOTAGES` entries).
    pub(super) fn new(values: &[u8]) -> Self {
        assert_eq!(values.len(), KEYS * FOOTAGES);
        Self {
            values: values.into(),
        }
    }

    /// Reads the table from an unpacked `bank0_CODE`.
    pub(super) fn from_code(code: &[u8]) -> Result<Self, String> {
        for at in OFFSETS {
            let Some(block) = code.get(at..at + BYTES) else {
                continue;
            };
            if fnv1a64(block) == TABLE_FNV {
                let values: Vec<u8> = block.iter().step_by(4).copied().collect();
                return Ok(Self::new(&values));
            }
        }
        Err("B3 key taper table not found (OS v1.66 and v1.68 are known)".into())
    }

    fn from_file(path: &Path) -> Result<Self, String> {
        Self::from_code(&dsp_image::bank0_code(path)?)
    }

    /// Weight of `footage` (0..9) for `key` (clamped to 0..=127) with its drawbar at 8.
    #[inline]
    pub(super) fn weight(&self, key: i32, footage: usize) -> f32 {
        let k = key.clamp(0, KEYS as i32 - 1) as usize;
        f32::from(self.values[k * FOOTAGES + footage]) * UNIT
    }
}

static CACHE: ImageCache<B3KeyTaper> = ImageCache::new();

/// The taper of the file `NS4_WAVE_TABLES` names; `Ok(None)` when it is unset.
pub(super) fn from_env() -> Result<Option<Arc<B3KeyTaper>>, String> {
    CACHE.get(
        std::env::var(WAVE_TABLES_ENV).ok().as_deref(),
        B3KeyTaper::from_file,
    )
}

/// Whether the taper can be loaded: `Ok(false)` when `NS4_WAVE_TABLES` is unset, `Err` when it
/// names a file that cannot be used.
pub fn firmware_status() -> Result<bool, String> {
    from_env().map(|t| t.is_some())
}

/// [`firmware_status`] for the file `path` names (the `NS4_WAVE_TABLES` text the caller was
/// given), whatever the process environment holds.
pub fn firmware_status_of(path: Option<&str>) -> Result<bool, String> {
    CACHE.get(path, B3KeyTaper::from_file).map(|t| t.is_some())
}

impl OrganLayer {
    /// Switches the firmware key taper on the B3 weight path (`--b3-key-weights`; a new layer has
    /// it off, the shared firmware options turn it on when `NS4_WAVE_TABLES` is readable, D1158).
    /// Without an OS update file the layer keeps its default weights (D22). Setup-time call
    /// (reads the file).
    pub fn set_b3_key_weights(&mut self, on: bool) {
        let taper = if on { self.parts.taper() } else { None };
        self.b3_weights.set_taper(taper);
    }

    /// Takes over the table of `old`: it is a run option, so Layer Init keeps it.
    pub(crate) fn keep_b3_key_weights(&mut self, old: &OrganLayer) {
        self.b3_weights.set_taper(old.b3_weights.taper());
    }

    /// `true` when the table is installed on this layer, whatever its model.
    pub fn b3_key_weights_loaded(&self) -> bool {
        self.b3_weights.taper().is_some()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::organ::b3_keys::{KEY_NOTES, KEY_W};
    use crate::organ::ToneWheelSource;

    #[test]
    fn weight_reads_key_by_footage_and_clamps_the_key() {
        let mut v = vec![0u8; KEYS * FOOTAGES];
        v[60 * FOOTAGES + 4] = 100;
        v[127 * FOOTAGES] = 7;
        let t = B3KeyTaper::new(&v);
        assert_eq!(t.weight(60, 4), 100.0 * UNIT);
        assert_eq!(t.weight(500, 0), 7.0 * UNIT);
        assert_eq!(t.weight(-3, 0), 0.0);
    }

    #[test]
    fn a_foreign_image_is_rejected() {
        assert!(B3KeyTaper::from_code(&vec![0; 0x30_0000]).is_err());
        assert!(B3KeyTaper::from_code(&[]).is_err());
    }

    fn b3_render(taper: Option<B3KeyTaper>) -> Vec<u32> {
        let mut o = OrganLayer::new(48_000.0);
        o.tonewheel_source = ToneWheelSource::B3Wheels;
        o.rotary_enabled = false;
        o.percussion_enabled = false;
        o.b3_weights.set_taper(taper.map(Arc::new));
        o.note_on(60);
        (0..2048).map(|_| o.render_frame()[0].to_bits()).collect()
    }

    #[test]
    fn the_table_changes_the_render_only_when_installed() {
        let plain = b3_render(None);
        let flat = B3KeyTaper::new(&[200; KEYS * FOOTAGES]);
        assert_ne!(b3_render(Some(flat)), plain);
        assert_eq!(b3_render(None), plain);
    }

    #[test]
    fn the_status_of_a_path_ignores_the_process_environment() {
        assert_eq!(firmware_status_of(None), Ok(false));
        assert_eq!(firmware_status_of(Some("  ")), Ok(false));
        assert!(firmware_status_of(Some("no-such-os-update-file")).is_err());
    }

    #[test]
    fn applying_the_options_again_keeps_the_installed_table() {
        let mut e = crate::engine::Stage4Engine::new(48_000.0);
        let table = Arc::new(B3KeyTaper::new(&[200; KEYS * FOOTAGES]));
        for o in [&mut e.organ_a, &mut e.organ_b] {
            o.b3_weights.set_taper(Some(table.clone()));
        }
        // a second `on` must not go back to the environment and the cache (audio thread)
        crate::render_opts_organ_click::apply_b3_key_weights(&mut e, Some(true));
        for o in [&e.organ_a, &e.organ_b] {
            assert!(o
                .b3_weights
                .taper()
                .is_some_and(|t| Arc::ptr_eq(&t, &table)));
        }
        crate::render_opts_organ_click::apply_b3_key_weights(&mut e, Some(false));
        assert!(!e.organ_a.b3_key_weights_loaded() && !e.organ_b.b3_key_weights_loaded());
    }

    /// Runs only where the unpacked image is present (local, never committed).
    #[test]
    fn the_image_table_reproduces_the_captured_weights() {
        let path = concat!(
            env!("CARGO_MANIFEST_DIR"),
            "/../../target/fw_unpacked/bank0_CODE.bin"
        );
        let Ok(code) = std::fs::read(path) else {
            return;
        };
        let t = B3KeyTaper::from_code(&code).expect("known image");
        for (&key, row) in KEY_NOTES.iter().zip(&KEY_W) {
            for (j, &w) in row.iter().enumerate() {
                let got = t.weight(i32::from(key), j);
                assert!((got - w).abs() < 2e-6, "key {key} footage {j}: {got} {w}");
            }
        }
        // the LLE weights of the upper footages (core-vs-lle-audio.md s8, 4 digits)
        for (key, j, w) in [(60, 4, 0.03052), (72, 6, 0.01575), (84, 5, 0.02011)] {
            assert!((t.weight(key, j) - w).abs() < 1e-5);
        }
    }
}
