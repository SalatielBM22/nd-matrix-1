//! Panel edit of the keyboard split (SPLIT ON/SET, Low / Mid / High points, manual p.39-40).
//!
//! Spec: `docs/specs/morph-and-zones.md` sections 2 and 6.
//!
//! One edit feeds both routing modes: the legacy [`KeybedSplitRouter`] points and the
//! [`ProgramRouting::split_active`] flags the firmware zone router reads under
//! [`FirmwareRouting::On`](super::FirmwareRouting). The firmware path takes the key of a point
//! from `split_router.splits[i].midi_note` (nearest of the 11 positions, `zone_table::split_setting_of`)
//! and its width from `crossfade`, so only the active flags need their own write.

use super::*;

impl Stage4Engine {
    /// Applies the Split screen state: `on` is SPLIT ON/SET, `enabled[i]` the Low / Mid / High point
    /// flag. A point is active when both are set. Field writes only: allocation free.
    pub fn set_split(
        &mut self,
        on: bool,
        enabled: [bool; 3],
        notes: [u8; 3],
        crossfade: [crate::morph::CrossfadeWidth; 3],
    ) {
        for (i, s) in self.split_router.splits.iter_mut().enumerate() {
            s.enabled = on && enabled[i];
            s.midi_note = notes[i].min(127);
            s.crossfade = crossfade[i];
            self.routing.split_active[i] = s.enabled;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::morph::CrossfadeWidth;

    #[test]
    fn set_split_drives_the_legacy_points_and_the_firmware_flags() {
        let mut e = Stage4Engine::new(48_000.0);
        let xf = [
            CrossfadeWidth::Off,
            CrossfadeWidth::Small,
            CrossfadeWidth::Large,
        ];
        e.set_split(true, [true, false, true], [42, 60, 200], xf);
        assert_eq!(e.routing.split_active, [true, false, true]);
        assert!(e.split_router.splits[0].enabled && !e.split_router.splits[1].enabled);
        assert_eq!(e.split_router.splits[2].midi_note, 127, "note clamped");
        assert_eq!(e.split_router.splits[2].crossfade, CrossfadeWidth::Large);
        e.set_split(false, [true; 3], [48, 60, 72], xf);
        assert_eq!(
            e.routing.split_active, [false; 3],
            "SPLIT off closes every point"
        );
        assert!(e.split_router.splits.iter().all(|s| !s.enabled));
    }
}
