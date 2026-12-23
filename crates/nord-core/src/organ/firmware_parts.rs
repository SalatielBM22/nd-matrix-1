//! Firmware derived organ parts, built where the engine is built, so that switching their option on
//! between audio blocks neither reads the OS update file nor allocates (D1200).
//!
//! Parts: the B3 wheel law, key taper and percussion weight tables, and the Farfisa, B3 Bass and B3
//! processor stages. `Stage4Engine::reserve_audio_stages` fills them. A layer that was never
//! reserved (offline tools, tests) reads the file when the option is switched on, as before.

use std::sync::Arc;

use super::b3_bass_fw::{self, BassImage};
use super::b3_bass_stage::B3BassStage;
use super::b3_key_taper::{self, B3KeyTaper};
use super::b3_perc_weights::{self, B3PercWeights};
use super::b3_wheel_law::{self, B3WheelLaw};
use super::b3_wheels::B3Wheels;
use super::farfisa_fw::{self, FarfisaImage};
use super::farfisa_keys::FarfisaKeys;
use super::OrganLayer;

/// The parts of one layer that wait for their option. A built stage is either here or installed
/// on the layer.
#[derive(Debug, Default)]
pub(super) struct FirmwareParts {
    /// Set by the reservation: nothing is loaded later, a missing part means no OS update file.
    reserved: bool,
    law: Option<Arc<B3WheelLaw>>,
    taper: Option<Arc<B3KeyTaper>>,
    perc: Option<Arc<B3PercWeights>>,
    pub(super) farfisa: Option<Box<FarfisaKeys>>,
    pub(super) b3_bass: Option<Box<B3BassStage>>,
    pub(super) b3_fw: Option<Box<B3BassStage>>,
}

/// Parts belong to the engine, not to a program: a snapshot or clipboard copy of a layer carries
/// none, and the live layer's are handed to the layer that replaces it.
impl Clone for FirmwareParts {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl FirmwareParts {
    /// Whether a later switch may still read the OS update file.
    pub(super) fn may_load(&self) -> bool {
        !self.reserved
    }

    fn table<T>(
        &self,
        parked: &Option<Arc<T>>,
        load: fn() -> Result<Option<Arc<T>>, String>,
    ) -> Option<Arc<T>> {
        if self.reserved {
            parked.clone()
        } else {
            load().ok().flatten()
        }
    }

    pub(super) fn law(&self) -> Option<Arc<B3WheelLaw>> {
        self.table(&self.law, b3_wheel_law::from_env)
    }

    pub(super) fn taper(&self) -> Option<Arc<B3KeyTaper>> {
        self.table(&self.taper, b3_key_taper::from_env)
    }

    pub(super) fn perc(&self) -> Option<Arc<B3PercWeights>> {
        self.table(&self.perc, b3_perc_weights::from_env)
    }

    /// Builds the stages of the images that exist (allocates).
    fn build_stages(&mut self, bass: Option<&BassImage>, farfisa: Option<&FarfisaImage>) {
        self.farfisa = farfisa.map(|i| Box::new(FarfisaKeys::new(i)));
        self.b3_bass = bass.map(|i| Box::new(B3BassStage::new(i)));
        self.b3_fw = bass.map(|i| Box::new(B3BassStage::new_b3(i)));
    }
}

/// Keeps a built stage with the engine when a layer is replaced: the new layer's parts get the old
/// layer's installed one (keys released), and it is installed at once if the new layer has the
/// option on and no stage of its own.
fn hand_over<T>(
    own: &mut Option<Box<T>>,
    parked: &mut Option<Box<T>>,
    old: &mut Option<Box<T>>,
    on: bool,
    release: fn(&mut T),
) {
    if own.is_some() {
        return;
    }
    if parked.is_none() {
        *parked = old.take().map(|mut stage| {
            release(&mut stage);
            stage
        });
    }
    if on {
        *own = parked.take();
    }
}

impl OrganLayer {
    /// Loads the tables and builds the stages of the OS update file that `NS4_WAVE_TABLES` or the
    /// app setting names, if any (D128). Setup time only: reads the file and allocates.
    pub(crate) fn reserve_firmware_parts(&mut self) {
        if self.parts.reserved {
            return;
        }
        // Each loader below reads the same file: unpack it once, and drop it at the end (D22).
        let _one_read = crate::dsp_image::share_reads();
        // The tail free wheel tables are built once per process; a stage selects them.
        let _ = B3Wheels::without_tail();
        self.parts.law = b3_wheel_law::from_env().ok().flatten();
        self.parts.taper = b3_key_taper::from_env().ok().flatten();
        self.parts.perc = b3_perc_weights::from_env().ok().flatten();
        let bass = b3_bass_fw::from_env().ok().flatten();
        let farfisa = farfisa_fw::from_env().ok().flatten();
        self.parts.build_stages(bass.as_deref(), farfisa.as_deref());
        self.parts.reserved = true;
    }

    /// Hands the parts of `old`, the layer this one replaces, to this layer.
    pub(super) fn take_firmware_parts(&mut self, old: &mut OrganLayer) {
        std::mem::swap(&mut self.parts, &mut old.parts);
        if !self.parts.reserved {
            return;
        }
        hand_over(
            &mut self.farfisa_keys,
            &mut self.parts.farfisa,
            &mut old.farfisa_keys,
            self.farfisa_processor,
            FarfisaKeys::release_all,
        );
        hand_over(
            &mut self.b3_bass,
            &mut self.parts.b3_bass,
            &mut old.b3_bass,
            self.b3_bass_processor,
            B3BassStage::release_all,
        );
        hand_over(
            &mut self.b3_fw,
            &mut self.parts.b3_fw,
            &mut old.b3_fw,
            self.b3_fw_processor,
            B3BassStage::release_all,
        );
    }

    /// Whether the B3 Bass image is there: reserved layers answer from what they hold, without
    /// reading the environment or the file.
    pub(crate) fn b3_stage_image_available(&self) -> bool {
        if self.parts.may_load() {
            matches!(b3_bass_fw::firmware_status(), Ok(true))
        } else {
            self.b3_bass.is_some() || self.parts.b3_bass.is_some()
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::organ::b3_bass_fw::synthetic_image;

    /// A layer reserved with the synthetic Bass image (no OS update file needed).
    fn reserved() -> OrganLayer {
        let mut o = OrganLayer::new(48_000.0);
        o.parts.build_stages(Some(&synthetic_image()), None);
        o.parts.reserved = true;
        o
    }

    #[test]
    fn switching_a_stage_on_moves_the_parked_one_in() {
        let mut o = reserved();
        assert!(o.b3_stage_image_available());
        o.set_b3_processor(true);
        assert!(o.b3_firmware_loaded() && o.parts.b3_fw.is_none());
        o.set_b3_bass_processor(true);
        assert!(o.b3_bass_firmware_loaded() && o.parts.b3_bass.is_none());
        assert!(o.b3_stage_image_available());
    }

    #[test]
    fn a_reserved_layer_loads_nothing_later() {
        let mut o = OrganLayer::new(48_000.0);
        o.parts.reserved = true;
        o.set_b3_processor(true);
        o.set_b3_bass_processor(true);
        o.set_farfisa_processor(true);
        o.set_b3_wheel_law(true);
        o.set_b3_key_weights(true);
        o.set_b3_percussion_weights(true);
        assert!(!o.b3_firmware_loaded() && !o.b3_bass_firmware_loaded());
        assert!(!o.farfisa_firmware_loaded() && !o.b3_wheel_law_loaded());
        assert!(!o.b3_key_weights_loaded() && !o.b3_percussion_weights_loaded());
        assert!(!o.b3_stage_image_available());
    }

    #[test]
    fn a_copy_of_a_layer_carries_no_parts() {
        let copy = reserved().clone();
        assert!(copy.parts.may_load() && copy.parts.b3_fw.is_none());
    }

    #[test]
    fn a_replacement_layer_keeps_the_stage_with_the_engine() {
        // Layer Init: the fresh layer has the option off, the stage waits in its parts.
        let mut live = reserved();
        live.set_b3_processor(true);
        live.note_on(60);
        let mut fresh = OrganLayer::new(48_000.0);
        fresh.take_firmware_parts(&mut live);
        assert!(!fresh.b3_firmware_loaded());
        assert!(fresh.parts.b3_fw.as_ref().is_some_and(|s| !s.active()));
        fresh.set_b3_processor(true);
        assert!(fresh.b3_firmware_loaded());

        // Undo: the old layer comes back with the option on and gets the stage at once.
        let mut old = live;
        old.take_firmware_parts(&mut fresh);
        assert!(old.b3_firmware_loaded() && old.parts.b3_fw.is_none());
    }

    #[test]
    fn a_layer_with_its_own_stage_keeps_it_and_the_spare_stays_parked() {
        let mut live = reserved();
        let mut incoming = OrganLayer::new(48_000.0);
        incoming.set_b3_processor_with(true, Some(&synthetic_image()));
        incoming.take_firmware_parts(&mut live);
        assert!(incoming.b3_firmware_loaded() && incoming.parts.b3_fw.is_some());
    }

    #[test]
    fn an_unreserved_layer_hands_over_no_stage() {
        let mut live = OrganLayer::new(48_000.0);
        live.set_b3_processor_with(true, Some(&synthetic_image()));
        let mut fresh = OrganLayer::new(48_000.0);
        fresh.take_firmware_parts(&mut live);
        assert!(fresh.parts.b3_fw.is_none() && live.b3_firmware_loaded());
    }
}
