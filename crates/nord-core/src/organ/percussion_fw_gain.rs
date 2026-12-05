//! Opt-in firmware dry gain of the B3 percussion (`--b3-percussion-gain on`).
//!
//! Research: `docs/research/organ-percussion-oracle.md`, D289. The real ARM writes `DM 0xB44C0 = 0.7`
//! (`0x3F333332`) when `kB3PercEnable` is on and `1.0` when it is off, for Normal and Soft, Slow and
//! Fast alike, and nothing ever changes it back while the percussion stays enabled. The B3
//! processor `0x121E2B` on the firmware machine scales its whole output by that word: with the same
//! key words the output of the enabled block is exactly 0.700000 of the disabled block's (test
//! `organ::b3_bass_fw::perc_oracle`). The legacy native dip is `0.708` for Normal only and only
//! while the percussion envelope is above `1e-4`.

use super::{OrganLayer, OrganModel};

/// VERIFIED: `f32::from_bits(0x3F333332)` = 0.7, the `DM 0xB44C0` the ARM sends with percussion on
/// (`organ/b3_perc_fw.rs::perc_block`, oracle ratio 0.700000 in `perc_oracle.rs`).
pub(super) const PERC_ON_DRY_GAIN: f32 = 0.7;

impl OrganLayer {
    /// Switches the firmware percussion dry gain (`--b3-percussion-gain on`); default off.
    pub fn set_percussion_fw_gain(&mut self, on: bool) {
        self.percussion_fw_gain = on;
    }

    /// Whether the firmware percussion dry gain is on.
    pub fn percussion_fw_gain_on(&self) -> bool {
        self.percussion_fw_gain
    }

    /// The drawbar bus scale of the percussion: the legacy dip (`0.708` for Normal while the
    /// envelope sounds, else 1.0) or, with the opt-in, the firmware `DM 0xB44C0` (0.7 while the
    /// percussion is enabled, 1.0 otherwise), on B3 layers only.
    pub(super) fn percussion_dip(&self) -> f32 {
        if self.model != OrganModel::B3 {
            return 1.0;
        }
        if self.percussion_fw_gain {
            return if self.percussion_enabled {
                PERC_ON_DRY_GAIN
            } else {
                1.0
            };
        }
        if self.percussion_enabled && !self.percussion_soft && self.percussion_env > 1e-4 {
            0.708
        } else {
            1.0
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::organ::types::NUM_TONEWHEELS;

    fn sum(fw: bool, enabled: bool, soft: bool, env: f32) -> f32 {
        let mut o = OrganLayer::new(48_000.0);
        o.percussion_enabled = enabled;
        o.percussion_soft = soft;
        o.set_percussion_fw_gain(fw);
        o.drawbars = [0, 0, 8, 0, 0, 0, 0, 0, 0];
        o.note_on(69);
        o.percussion_env = env; // note_on starts the envelope at 1.0
        let mut buses = [[0.0f32; NUM_TONEWHEELS]; 2];
        buses[0][45] = 1.0;
        o.sum_drawbars(&buses, 1)[0]
    }

    #[test]
    fn default_keeps_the_legacy_dip_only_for_sounding_normal_percussion() {
        let base = sum(false, false, false, 0.0);
        assert!((sum(false, true, false, 1.0) / base - 0.708).abs() < 1e-6);
        assert_eq!(sum(false, true, true, 1.0), base);
        assert_eq!(sum(false, true, false, 0.0), base);
    }

    #[test]
    fn opt_in_is_the_firmware_dry_gain_for_soft_and_decayed_percussion_too() {
        let base = sum(true, false, false, 0.0);
        for (soft, env) in [(false, 1.0), (true, 1.0), (true, 0.0), (false, 0.0)] {
            assert!(
                (sum(true, true, soft, env) / base - 0.7).abs() < 1e-6,
                "{soft} {env}"
            );
        }
        assert_eq!(sum(true, false, true, 1.0), base);
    }

    #[test]
    fn the_switch_reads_back_and_other_models_are_untouched() {
        let mut o = OrganLayer::new(48_000.0);
        assert!(!o.percussion_fw_gain_on());
        o.set_percussion_fw_gain(true);
        assert!(o.percussion_fw_gain_on());
        o.model = OrganModel::Vox;
        o.percussion_enabled = true;
        assert_eq!(o.percussion_dip(), 1.0);
    }
}
