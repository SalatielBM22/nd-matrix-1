//! FX focus of the modern effects bay: which FX slot its tabs address.
//!
//! The bay's `state.fx_focus` has six values (`0` Org, `1` Pno, `2` Syn, `3` Glb, `4` Grp P,
//! `5` Grp S), while the classic panel's `fx_focus` is `0` Organ, `1` Piano, `2..=4` Synth A/B/C
//! (`panel::ui_state::fx::slot_for`). The bay must not pass its value as a slot: `Syn` (2) would
//! edit Piano B and `Glb` (3) Synth A.

use crate::audio::FX_SLOTS;

/// FX slot (`0` Organ, `1..=2` Piano A/B, `3..=5` Synth A/B/C) the modern tab edits.
///
/// - `Org`, `Pno`, `Syn`: Organ, the Piano layer in focus (`piano_b`), Synth A.
/// - `Glb`: Organ chain. ASSUMED: the manual has no "global" chain; GLOBAL (p.48) shares Delay,
///   Comp and Reverb from a source layer, and the tab's first slot is the natural source. Confirm
///   with the tab's intended behaviour.
/// - `Grp P` / `Grp S`: the first layer of the Piano / Synth section, where a GROUP edit starts.
pub fn modern_fx_slot(fx_focus: usize, piano_b: bool) -> u8 {
    let piano = 1 + u8::from(piano_b);
    let slot = match fx_focus {
        1 | 4 => piano,
        2 | 5 => 3,
        _ => 0,
    };
    slot.min(FX_SLOTS as u8 - 1)
}

/// Press of a Piano FX chip: focus the Piano, and a second press steps to Layer B when it is
/// active (the classic `FxUi::focus_press`). Without an active Layer B the focus stays on A.
pub fn piano_fx_press(fx_focus: &mut usize, piano_b: &mut bool, b_active: bool) {
    if *fx_focus == 1 && b_active {
        *piano_b = !*piano_b;
    } else {
        *fx_focus = 1;
        *piano_b = *piano_b && b_active;
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn piano_chip_steps_between_layers_only_when_b_is_active() {
        let (mut focus, mut b) = (0, false);
        super::piano_fx_press(&mut focus, &mut b, true);
        assert_eq!((focus, b), (1, false));
        super::piano_fx_press(&mut focus, &mut b, true);
        assert!(b, "second press steps to Layer B");
        assert_eq!(super::modern_fx_slot(focus, b), 2);
        super::piano_fx_press(&mut focus, &mut b, false);
        assert!(!b, "B inactive: back on A");
    }

    use super::*;

    #[test]
    fn tabs_address_the_slot_of_their_section() {
        assert_eq!(modern_fx_slot(0, false), 0, "Org");
        assert_eq!(modern_fx_slot(1, false), 1, "Pno = Piano A");
        assert_eq!(modern_fx_slot(1, true), 2, "Pno with Layer B in focus");
        assert_eq!(modern_fx_slot(2, false), 3, "Syn = Synth A, not Piano B");
        assert_eq!(modern_fx_slot(3, false), 0, "Glb");
        assert_eq!(modern_fx_slot(4, true), 2, "Grp P follows the Piano layer");
        assert_eq!(modern_fx_slot(5, false), 3, "Grp S = first Synth layer");
    }

    #[test]
    fn every_focus_value_is_a_valid_slot() {
        for f in 0..10 {
            for b in [false, true] {
                assert!((modern_fx_slot(f, b) as usize) < FX_SLOTS);
            }
        }
    }

    #[test]
    fn disagrees_with_the_classic_slot_for_the_synth_tab() {
        // The classic panel reads focus 2 as Synth A too, but 3 and 4 as Synth B / C.
        use crate::panel::ui_state::fx::slot_for;
        assert_eq!(slot_for(2, false), usize::from(modern_fx_slot(2, false)));
        assert_ne!(slot_for(3, false), usize::from(modern_fx_slot(3, false)));
    }
}
