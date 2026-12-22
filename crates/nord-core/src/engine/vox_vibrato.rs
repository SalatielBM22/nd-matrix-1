//! Opt-in (`--vox-vibrato-program on`): a Vox layer takes its vibrato depth from the program's Vox
//! vibrato type instead of the B3 type (`cbin/organ_vibrato_types.rs`). Off by default.

use super::Stage4Engine;
use crate::cbin::organ_preset::OrganPresetDecoded;
use crate::organ::{OrganModel, ScannerMode};

/// The switch and, per organ layer, the `(B3 type, Vox type)` modes of the loaded program.
#[derive(Debug, Clone, Copy, Default)]
pub(super) struct VoxVibrato {
    from_program: bool,
    loaded: [Option<(ScannerMode, ScannerMode)>; 2],
}

impl Stage4Engine {
    /// Switches the Vox vibrato source, for the loaded program and every later one. A layer whose
    /// mode was changed after the load keeps it.
    pub fn set_vox_vibrato_from_program(&mut self, on: bool) {
        if self.vox_vibrato.from_program != on {
            self.vox_vibrato.from_program = on;
            self.retarget_vox_vibrato();
        }
    }

    /// Records the modes of `org` and applies the switch (called by the program load).
    pub(super) fn load_vox_vibrato(&mut self, org: &OrganPresetDecoded) {
        self.vox_vibrato.loaded = [org.vibrato_on, org.vibrato_on_b]
            .map(|on| Some((org.scanner_mode(on), org.vox_scanner_mode(on)?)));
        if self.vox_vibrato.from_program {
            self.retarget_vox_vibrato();
        }
    }

    fn retarget_vox_vibrato(&mut self) {
        let on = self.vox_vibrato.from_program;
        let loaded = self.vox_vibrato.loaded;
        for (organ, modes) in [&mut self.organ_a, &mut self.organ_b]
            .into_iter()
            .zip(loaded)
        {
            let Some((b3, vox)) = modes else { continue };
            let (from, to) = if on { (b3, vox) } else { (vox, b3) };
            if organ.model == OrganModel::Vox && organ.scanner_mode == from {
                organ.scanner_mode = to;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A program with B3 type C3 (5) and Vox type V1 (0), both layers Vox with vibrato on.
    fn program() -> OrganPresetDecoded {
        let zeros = [0; OrganPresetDecoded::PAYLOAD_LEN];
        let mut p = OrganPresetDecoded::unpack(&zeros).unwrap();
        p.vibrato_type = 5;
        (p.model, p.model_b) = (OrganModel::Vox, OrganModel::Vox);
        (p.vibrato_on, p.vibrato_on_b) = (true, true);
        p
    }

    fn modes(e: &Stage4Engine) -> [ScannerMode; 2] {
        [e.organ_a.scanner_mode, e.organ_b.scanner_mode]
    }

    #[test]
    fn default_keeps_the_b3_type_and_the_switch_works_before_or_after_the_load() {
        let mut e = Stage4Engine::new(48_000.0);
        e.apply_organ_section(&program());
        assert_eq!(modes(&e), [ScannerMode::C3; 2]);
        e.set_vox_vibrato_from_program(true);
        assert_eq!(modes(&e), [ScannerMode::V1; 2]);
        e.set_vox_vibrato_from_program(false);
        assert_eq!(modes(&e), [ScannerMode::C3; 2]);

        let mut early = Stage4Engine::new(48_000.0);
        early.set_vox_vibrato_from_program(true);
        early.apply_organ_section(&program());
        assert_eq!(modes(&early), [ScannerMode::V1; 2]);
    }

    #[test]
    fn other_models_and_later_edits_are_left_alone() {
        let mut p = program();
        p.model_b = OrganModel::B3;
        let mut e = Stage4Engine::new(48_000.0);
        e.apply_organ_section(&p);
        e.organ_a.scanner_mode = ScannerMode::V2;
        e.set_vox_vibrato_from_program(true);
        assert_eq!(modes(&e), [ScannerMode::V2, ScannerMode::C3]);
    }
}
