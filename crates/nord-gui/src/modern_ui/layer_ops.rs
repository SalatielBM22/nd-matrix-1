//! Section-level layer operations of the Modern UI strips: SOLO and Layer Init (manual p.18, p.23, p.27, p.43).
//!
//! Layer order is the engine's `LayerId` order: Organ A, B, Piano A, B, Synth A, B, C.

use super::zones::{LayerKb, Section};
use crate::library::BackupLibraryState;
use nord_core::engine::LayerInitTarget;

/// Points the library's piano and sample load targets at the layers the Modern UI has in focus.
///
/// The library keeps `piano_slot_b` and `synth_layer_idx` for loads that do not name a layer
/// (browser pick, file drop). Only the classic panel used to set them (from its own focus), so in
/// the Modern UI a preset picked with Piano B or Synth B / C focused always landed on layer A
/// (issue #969).
pub fn sync_load_targets(kb: &LayerKb, library: &mut BackupLibraryState) {
    library.piano_slot_b = kb.focus(Section::Piano) == 1;
    library.synth_layer_idx = kb.focus(Section::Synth);
}

/// ON flags of the 7 layers after a SOLO click on `section`.
///
/// Turning SOLO on (manual p.18: "activates only the Organ, turning off the Piano and Synth
/// sections") switches every layer of the other sections off and keeps the soloed section, with
/// layer A on if it had none. Turning it off brings layer A of each other section back (the
/// hardware does not record the previous state; ASSUMED, as before).
pub fn solo_flags(mut on: [bool; 7], section: Section, solo_on: bool) -> [bool; 7] {
    let own = section.first_layer()..section.first_layer() + section.layers();
    for (i, flag) in on.iter_mut().enumerate() {
        if own.contains(&i) {
            continue;
        }
        let is_layer_a = [0, 2, 4].contains(&i);
        *flag = !solo_on && is_layer_a;
    }
    if !on[own.clone()].iter().any(|f| *f) {
        on[own.start] = true;
    }
    on
}

/// Whether `section` is the only active one (the SOLO chip is lit).
pub fn is_solo(on: [bool; 7], section: Section) -> bool {
    let own = section.first_layer()..section.first_layer() + section.layers();
    on.iter().enumerate().all(|(i, f)| own.contains(&i) || !f) && on[own].iter().any(|f| *f)
}

/// Layer Init target of the strip's reset button for the focused layer.
///
/// The Organ resets both layers (the engine has no single-layer Organ init), Piano and Synth reset
/// the focused layer.
pub fn init_target(section: Section, focus: usize) -> LayerInitTarget {
    match (section, focus) {
        (Section::Organ, _) => LayerInitTarget::OrganAb,
        (Section::Piano, 0) => LayerInitTarget::PianoA,
        (Section::Piano, _) => LayerInitTarget::PianoB,
        (Section::Synth, 0) => LayerInitTarget::SynthA,
        (Section::Synth, 1) => LayerInitTarget::SynthB,
        (Section::Synth, _) => LayerInitTarget::SynthC,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn load_targets_follow_the_focused_layers() {
        let mut kb = LayerKb::default();
        let mut lib = BackupLibraryState::new();
        sync_load_targets(&kb, &mut lib);
        assert!(!lib.piano_slot_b && lib.synth_layer_idx == 0);
        kb.click_layer(Section::Piano, 1, false);
        kb.click_layer(Section::Synth, 2, false);
        sync_load_targets(&kb, &mut lib);
        assert!(
            lib.piano_slot_b,
            "Piano B focused: the preset goes to Piano B"
        );
        assert_eq!(
            lib.synth_layer_idx, 2,
            "Synth C focused: the sample goes to Synth C"
        );
    }

    #[test]
    fn solo_turns_every_layer_of_the_other_sections_off() {
        let all = [true; 7];
        let on = solo_flags(all, Section::Organ, true);
        assert_eq!(on, [true, true, false, false, false, false, false]);
        assert!(is_solo(on, Section::Organ));
        let on = solo_flags(all, Section::Synth, true);
        assert_eq!(on, [false, false, false, false, true, true, true]);
        assert!(is_solo(on, Section::Synth));
    }

    #[test]
    fn solo_keeps_the_soloed_layers_and_adds_a_when_none_is_on() {
        let on = solo_flags(
            [false, true, true, true, true, false, false],
            Section::Piano,
            true,
        );
        assert_eq!(on, [false, false, true, true, false, false, false]);
        let on = solo_flags(
            [true, true, false, false, false, false, false],
            Section::Piano,
            true,
        );
        assert_eq!(
            on,
            [false, false, true, false, false, false, false],
            "layer A comes on"
        );
    }

    #[test]
    fn leaving_solo_restores_layer_a_of_the_other_sections() {
        let on = solo_flags(
            [false, false, true, false, false, false, false],
            Section::Piano,
            false,
        );
        assert_eq!(on, [true, false, true, false, true, false, false]);
        assert!(!is_solo(on, Section::Piano));
    }

    #[test]
    fn init_targets_follow_the_focused_layer() {
        assert_eq!(init_target(Section::Organ, 1), LayerInitTarget::OrganAb);
        assert_eq!(init_target(Section::Piano, 0), LayerInitTarget::PianoA);
        assert_eq!(init_target(Section::Piano, 1), LayerInitTarget::PianoB);
        assert_eq!(init_target(Section::Synth, 0), LayerInitTarget::SynthA);
        assert_eq!(init_target(Section::Synth, 1), LayerInitTarget::SynthB);
        assert_eq!(init_target(Section::Synth, 2), LayerInitTarget::SynthC);
    }
}
