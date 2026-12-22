//! Firmware wheel law of the B3 drawbar weights (on by default wherever `NS4_WAVE_TABLES` names
//! an OS update file, D1152; `render_opts_organ_click::default_b3_wheel_law`): tonewheel leakage (Tonewheel Mode) and
//! the Click Level curve. Spec: `docs/specs/organ-engine.md` section 3.4.1. Research:
//! `docs/research/organ-bleed-click.md`, decision D500.
//!
//! The ARM keeps one integer weight per window slot `i` (`i = wheel - 12`, 79 slots), the sum of
//! the drawbar items of the held keys. It adds a leakage sum of the other slots and multiplies by
//! a per-slot curve before it sends the word to the DSP:
//!
//! `out[i] = (w[i] + sum_j M[j][i] w[j] / 2^shift) * curve[i]`
//!
//! | Tonewheel Mode | `shift` | source slots `j` |
//! |---|---|---|
//! | Clean | no leakage | none |
//! | Vintage 1 | 14 | `j >= i - 12` |
//! | Vintage 2 | 12 | all |
//!
//! `curve` is 1 for Click Level Normal and the firmware table for High. Both tables are read at
//! setup time from the user's own OS update file (D128); nothing of them is stored here. The law
//! is applied to the drawbar targets of `b3_weights.rs` only (not percussion, not the B3 Bass or
//! B3 processor stages). Real-time safe: `apply` uses fixed arrays.

use super::b3_keys::WHEEL_GAIN;
use super::types::NUM_TONEWHEELS;
use super::OrganLayer;
use crate::dsp_image::{self, cache::ImageCache};
use crate::engine::TonewheelMode;
use crate::render_opts_wave::WAVE_TABLES_ENV;
use std::path::Path;
use std::sync::Arc;

/// Window slots of the law.
///
/// VERIFIED: the drawbar record sends 79 words from wheel base 24 (`tools/arm_b3_wheel_law.py
/// verify`: 16 sender objects, the B3 ones `base 24, count 79`).
pub const SLOTS: usize = 79;
/// Tonewheel of slot 0.
///
/// VERIFIED: a C4 key-down writes slots 12, 24, 31 for the 16', 8' and 5 1/3' bars, the wheels 24,
/// 36 and 43 of [`super::b3_keys::fold_wheel`] (same tool, `keydown`).
const FIRST_WHEEL: usize = 12;
/// Source slots below the destination that Vintage 1 still mixes in.
///
/// VERIFIED: `add r1, r2, #0xc` at `0xC00BDAC0`; `tools/arm_b3_wheel_law.py verify` (0 differing
/// words over random weight vectors).
const VINTAGE1_REACH: usize = 12;
/// VERIFIED: `asr #0xe` at `0xC00BDB28`, same check.
const VINTAGE1_SHIFT: u32 = 14;
/// VERIFIED: `asr #0xc` at `0xC00BDB88`, same check.
const VINTAGE2_SHIFT: u32 = 12;

/// `bank0_CODE` byte offsets of the 79 x 79 matrix (`M[source][destination]`, bytes) and of the
/// High curve (79 doubles), for OS v1.66 and v1.68.
///
/// VERIFIED: located in both images by `python tools/arm_b3_wheel_law.py locate`; the content of
/// both versions is identical (fingerprints below).
const OFFSETS: [(usize, usize); 2] = [(0x2B_18B4, 0x2B_0908), (0x2B_1C1C, 0x2B_0C70)];
/// FNV-1a 64 of the two blocks (a check value, not firmware content).
const MATRIX_FNV: u64 = 0x8b84_c2b6_b9ef_4ed3;
const CURVE_FNV: u64 = 0xccaf_de31_31e5_3c65;

/// The two firmware tables.
pub struct B3WheelLaw {
    matrix: Box<[u8]>,
    high: [f32; SLOTS],
}

// no derive: a debug dump must not print firmware table bytes
impl std::fmt::Debug for B3WheelLaw {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("B3WheelLaw")
    }
}

fn fnv1a64(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |h, &b| {
        (h ^ u64::from(b)).wrapping_mul(0x0100_0000_01b3)
    })
}

impl B3WheelLaw {
    /// Builds the law from its two tables; `matrix` is row major by source slot.
    pub(super) fn new(matrix: &[u8], high: [f32; SLOTS]) -> Self {
        assert_eq!(matrix.len(), SLOTS * SLOTS);
        Self {
            matrix: matrix.into(),
            high,
        }
    }

    /// Reads the tables from an unpacked `bank0_CODE`.
    pub(super) fn from_code(code: &[u8]) -> Result<Self, String> {
        for (m, c) in OFFSETS {
            let (Some(matrix), Some(curve)) =
                (code.get(m..m + SLOTS * SLOTS), code.get(c..c + SLOTS * 8))
            else {
                continue;
            };
            if fnv1a64(matrix) != MATRIX_FNV || fnv1a64(curve) != CURVE_FNV {
                continue;
            }
            let (words, _) = curve.as_chunks::<8>();
            let mut high = [1.0; SLOTS];
            for (out, w) in high.iter_mut().zip(words) {
                *out = f64::from_le_bytes(*w) as f32;
            }
            return Ok(Self::new(matrix, high));
        }
        Err("B3 wheel law tables not found (OS v1.66 and v1.68 are known)".into())
    }

    fn from_file(path: &Path) -> Result<Self, String> {
        Self::from_code(&dsp_image::bank0_code(path)?)
    }

    /// Applies the law to the per-wheel targets `A[wheel] * w` in place. Clean with Click Level
    /// Normal leaves them bit identical.
    pub(super) fn apply(&self, t: &mut [f32; NUM_TONEWHEELS], mode: TonewheelMode, high: bool) {
        let shift = match mode {
            TonewheelMode::Clean => None,
            TonewheelMode::Vintage1 => Some((VINTAGE1_SHIFT, VINTAGE1_REACH)),
            TonewheelMode::Vintage2 => Some((VINTAGE2_SHIFT, SLOTS)),
        };
        if shift.is_none() && !high {
            return;
        }
        let mut w = [0.0f32; SLOTS];
        for (i, w) in w.iter_mut().enumerate() {
            *w = t[i + FIRST_WHEEL] / WHEEL_GAIN[i];
        }
        for i in 0..SLOTS {
            let mut out = w[i];
            if let Some((shift, reach)) = shift {
                let from = i.saturating_sub(reach);
                let sum: f32 = (from..SLOTS)
                    .map(|j| f32::from(self.matrix[j * SLOTS + i]) * w[j])
                    .sum();
                out += sum / (1u32 << shift) as f32;
            }
            if high {
                out *= self.high[i];
            }
            t[i + FIRST_WHEEL] = out * WHEEL_GAIN[i];
        }
    }
}

static CACHE: ImageCache<B3WheelLaw> = ImageCache::new();

/// The law of the file `NS4_WAVE_TABLES` names; `Ok(None)` when it is unset.
pub(super) fn from_env() -> Result<Option<Arc<B3WheelLaw>>, String> {
    CACHE.get(
        std::env::var(WAVE_TABLES_ENV).ok().as_deref(),
        B3WheelLaw::from_file,
    )
}

/// Whether the law can be loaded: `Ok(false)` when `NS4_WAVE_TABLES` is unset, `Err` when it
/// names a file that cannot be used.
pub fn firmware_status() -> Result<bool, String> {
    from_env().map(|l| l.is_some())
}

/// [`firmware_status`] for the file `path` names (the `NS4_WAVE_TABLES` text the caller was
/// given), whatever the process environment holds.
pub fn firmware_status_of(path: Option<&str>) -> Result<bool, String> {
    CACHE.get(path, B3WheelLaw::from_file).map(|t| t.is_some())
}

impl OrganLayer {
    /// Switches the firmware wheel law on the B3 weight path (`--b3-wheel-law`; a new layer has it
    /// off, the shared firmware options turn it on when `NS4_WAVE_TABLES` is readable, D1152). The
    /// mode and the click curve follow [`super::OrganGlobals`]. Without an OS update file the
    /// layer keeps its default weights (D22). Setup-time call (reads the file).
    pub fn set_b3_wheel_law(&mut self, on: bool) {
        let law = if on { self.parts.law() } else { None };
        self.set_b3_wheel_law_tables(law);
    }

    /// [`Self::set_b3_wheel_law`] with explicit tables.
    pub(super) fn set_b3_wheel_law_tables(&mut self, law: Option<Arc<B3WheelLaw>>) {
        self.b3_weights.set_law(law);
    }

    /// Takes over the tables of `old`: they are a run option, so Layer Init keeps them.
    pub(crate) fn keep_b3_wheel_law(&mut self, old: &OrganLayer) {
        self.set_b3_wheel_law_tables(old.b3_weights.law());
    }

    /// `true` when the tables are installed on this layer, whatever its model.
    pub fn b3_wheel_law_loaded(&self) -> bool {
        self.b3_weights.has_law()
    }

    /// `true` while the law shapes this layer's B3 weights (it then owns the leakage and the
    /// Click Level).
    pub fn b3_wheel_law_active(&self) -> bool {
        self.b3_weights.has_law() && self.b3_weights_active() && !self.b3_fw_active()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::organ::{OrganGlobals, ToneWheelSource};

    /// One leakage path in each reach class and a curve of 0.5 (synthetic, not firmware).
    fn synthetic() -> B3WheelLaw {
        let mut m = vec![0u8; SLOTS * SLOTS];
        m[24 * SLOTS + 30] = 64; // source below the destination, within 12
        m[10 * SLOTS + 60] = 128; // source 50 slots below: Vintage 2 only
        m[50 * SLOTS + 2] = 32; // source above the destination
        B3WheelLaw::new(&m, [0.5; SLOTS])
    }

    fn targets(slots: &[usize]) -> [f32; NUM_TONEWHEELS] {
        let mut t = [0.0; NUM_TONEWHEELS];
        for &i in slots {
            t[i + FIRST_WHEEL] = WHEEL_GAIN[i];
        }
        t
    }

    fn slot(t: &[f32; NUM_TONEWHEELS], i: usize) -> f32 {
        t[i + FIRST_WHEEL] / WHEEL_GAIN[i]
    }

    #[test]
    fn clean_normal_is_bit_identical() {
        let mut t = targets(&[10, 24, 50]);
        let before = t.map(f32::to_bits);
        synthetic().apply(&mut t, TonewheelMode::Clean, false);
        assert_eq!(t.map(f32::to_bits), before);
    }

    #[test]
    fn vintage_modes_leak_with_their_shift_and_reach() {
        let law = synthetic();
        let run = |mode| {
            let mut t = targets(&[10, 24, 50]);
            law.apply(&mut t, mode, false);
            t
        };
        let v1 = run(TonewheelMode::Vintage1);
        assert!((slot(&v1, 30) - 64.0 / 16_384.0).abs() < 1e-7);
        assert!((slot(&v1, 2) - 32.0 / 16_384.0).abs() < 1e-7);
        assert_eq!(slot(&v1, 60), 0.0, "Vintage 1 reaches 12 slots down only");
        let v2 = run(TonewheelMode::Vintage2);
        assert!((slot(&v2, 30) - 64.0 / 4096.0).abs() < 1e-7);
        assert!((slot(&v2, 60) - 128.0 / 4096.0).abs() < 1e-7);
        assert!(
            (slot(&v2, 24) - 1.0).abs() < 1e-6,
            "direct weight unchanged"
        );
    }

    #[test]
    fn high_click_is_a_weight_curve_not_a_louder_click() {
        let mut t = targets(&[24]);
        synthetic().apply(&mut t, TonewheelMode::Clean, true);
        assert!((slot(&t, 24) - 0.5).abs() < 1e-6);
    }

    #[test]
    fn a_foreign_image_is_rejected() {
        assert!(B3WheelLaw::from_code(&vec![0; 0x30_0000]).is_err());
        assert!(B3WheelLaw::from_code(&[]).is_err());
    }

    fn b3_layer(law: bool, globals: OrganGlobals) -> Vec<u32> {
        let mut o = OrganLayer::new(48_000.0);
        o.tonewheel_source = ToneWheelSource::B3Wheels;
        o.rotary_enabled = false;
        o.percussion_enabled = false;
        o.globals = globals;
        if law {
            o.set_b3_wheel_law_tables(Some(Arc::new(synthetic())));
        }
        o.note_on(60);
        (0..2048).map(|_| o.render_frame()[0].to_bits()).collect()
    }

    #[test]
    fn the_default_render_ignores_the_law_and_the_globals_select_it() {
        let clean = OrganGlobals {
            tonewheel_mode: TonewheelMode::Clean,
            ..OrganGlobals::default()
        };
        let plain = b3_layer(false, OrganGlobals::default());
        // the new globals fields alone change nothing
        assert_eq!(b3_layer(false, clean), plain);
        // Clean with the law has no leakage at all, so it also drops the native bleed
        let no_bleed = OrganGlobals {
            crosstalk_scale: 0.0,
            ..clean
        };
        assert_eq!(b3_layer(true, clean), b3_layer(false, no_bleed));
        assert_ne!(b3_layer(true, OrganGlobals::default()), plain);
        let high = OrganGlobals {
            click_high: true,
            click_scale: 2.0,
            ..clean
        };
        assert_ne!(b3_layer(true, high), b3_layer(true, clean));
    }

    #[test]
    fn a_mode_change_retargets_a_held_key() {
        let mut o = OrganLayer::new(48_000.0);
        o.tonewheel_source = ToneWheelSource::B3Wheels;
        o.set_b3_wheel_law_tables(Some(Arc::new(synthetic())));
        o.globals.tonewheel_mode = TonewheelMode::Clean;
        o.note_on(60);
        let bus = [1.0; NUM_TONEWHEELS];
        let run = |o: &mut OrganLayer| (0..256).map(|_| o.sum_b3_weights(&bus)).last();
        let clean = run(&mut o);
        o.globals.tonewheel_mode = TonewheelMode::Vintage2;
        assert_ne!(run(&mut o), clean);
        assert!(o.b3_wheel_law_active());
        o.set_b3_wheel_law_tables(None);
        assert!(!o.b3_wheel_law_active());
    }

    #[test]
    fn the_law_replaces_the_native_bleed() {
        let run = |crosstalk: f32, law: bool| {
            let mut o = OrganLayer::new(48_000.0);
            o.tonewheel_source = ToneWheelSource::B3Wheels;
            o.rotary_enabled = false;
            o.crosstalk_level = crosstalk;
            if law {
                o.set_b3_wheel_law_tables(Some(Arc::new(synthetic())));
            }
            o.note_on(60);
            (0..2048)
                .map(|_| o.render_frame()[0].to_bits())
                .collect::<Vec<_>>()
        };
        assert_ne!(run(1.0, false), run(0.0, false), "default keeps the bleed");
        assert_eq!(run(1.0, true), run(0.0, true));
    }

    #[test]
    fn the_status_of_a_path_ignores_the_process_environment() {
        assert_eq!(firmware_status_of(None), Ok(false));
        assert_eq!(firmware_status_of(Some("  ")), Ok(false));
        assert!(firmware_status_of(Some("no-such-os-update-file")).is_err());
    }

    #[test]
    fn applying_the_options_again_keeps_the_installed_tables() {
        let mut e = crate::engine::Stage4Engine::new(48_000.0);
        let law = Arc::new(synthetic());
        for o in [&mut e.organ_a, &mut e.organ_b] {
            o.set_b3_wheel_law_tables(Some(law.clone()));
        }
        // a second `on` must not go back to the environment and the cache (audio thread)
        crate::render_opts_organ_click::apply_b3_wheel_law(&mut e, Some(true));
        for o in [&e.organ_a, &e.organ_b] {
            assert!(o.b3_weights.law().is_some_and(|l| Arc::ptr_eq(&l, &law)));
        }
        crate::render_opts_organ_click::apply_b3_wheel_law(&mut e, Some(false));
        assert!(!e.organ_a.b3_wheel_law_loaded() && !e.organ_b.b3_wheel_law_loaded());
    }

    #[test]
    fn layer_init_keeps_the_law() {
        use crate::engine::{LayerInitTarget, Stage4Engine};
        for target in [LayerInitTarget::OrganAb, LayerInitTarget::All] {
            let mut e = Stage4Engine::new(48_000.0);
            for o in [&mut e.organ_a, &mut e.organ_b] {
                o.set_b3_wheel_law_tables(Some(Arc::new(synthetic())));
            }
            e.layer_init(target);
            assert!(e.organ_a.b3_wheel_law_loaded());
            assert!(e.organ_b.b3_wheel_law_loaded());
        }
    }

    #[test]
    fn keeping_no_law_leaves_a_fresh_layer_untouched() {
        let run = |keep: bool| {
            let mut o = OrganLayer::new(48_000.0);
            if keep {
                o.keep_b3_wheel_law(&OrganLayer::new(48_000.0));
            }
            let mut out: Vec<_> = (0..512).map(|_| o.render_frame()[0].to_bits()).collect();
            o.note_on(60);
            out.extend((0..2048).map(|_| o.render_frame()[0].to_bits()));
            (out, o.b3_weights.active())
        };
        let mut o = OrganLayer::new(48_000.0);
        o.keep_b3_wheel_law(&OrganLayer::new(48_000.0));
        assert!(!o.b3_weights.active(), "nothing to retarget without a law");
        assert_eq!(run(true), run(false));
    }

    /// Runs only with `NS4_WAVE_TABLES` naming an OS update file (never in CI).
    #[test]
    fn the_real_update_file_yields_the_verified_levels() {
        let Ok(Some(law)) = from_env() else { return };
        let db = |x: f32| 20.0 * x.log10();
        // levels of `tools/arm_b3_wheel_law.py verify` / the ARM run, one unit weight in slot 0
        let leaked = |mode, slot_at: usize| {
            let mut t = targets(&[0]);
            law.apply(&mut t, mode, false);
            db(slot(&t, slot_at))
        };
        assert!((leaked(TonewheelMode::Vintage1, 1) + 84.3).abs() < 0.1);
        assert!((leaked(TonewheelMode::Vintage2, 1) + 72.2).abs() < 0.1);
        assert!((leaked(TonewheelMode::Vintage2, 48) + 50.0).abs() < 0.1);
        assert!((db(law.high[SLOTS - 1]) + 5.81).abs() < 0.01);
    }
}
