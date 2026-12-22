//! The banks a reopened project needs: the saved program's, then each saved preset's and each
//! hand pick in the order they were made (TD-21).

use crate::saved_sound::{preset_targets, SavedSound, BANKS};
use nord_core::cbin::SectionPreset;

/// Library entry per bank: piano A / B, synth A / B / C.
type Banks = [Option<String>; BANKS];

/// `base` is what the program names; `resolve` gives a preset's references in the same order.
pub(super) fn restored_sounds(
    sound: &SavedSound,
    mut banks: Banks,
    resolve: impl Fn(&SectionPreset) -> Banks,
) -> Banks {
    let pick = |banks: &mut Banks, picked: &Banks| {
        for (slot, picked) in banks.iter_mut().zip(picked) {
            if picked.is_some() {
                slot.clone_from(picked);
            }
        }
    };
    for saved in &sound.presets {
        let Some((preset, single)) = saved.decode() else {
            continue;
        };
        pick(&mut banks, &saved.under);
        let refs = resolve(&preset);
        for (slot, source) in banks.iter_mut().zip(preset_targets(&preset, single)) {
            if let Some(entry) = source.and_then(|i| refs.get(i).cloned().flatten()) {
                *slot = Some(entry);
            }
        }
    }
    pick(&mut banks, &sound.banks);
    banks
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::loader::LoadJob;
    use nord_core::cbin::PianoPresetDecoded;
    use nord_core::morph::LayerId;

    fn piano(single: Option<LayerId>, sound: &mut SavedSound) {
        let mut p = PianoPresetDecoded::default();
        p.layer_a.enabled = true;
        p.layer_b.enabled = false;
        let job = LoadJob::Preset {
            preset: Box::new(SectionPreset::Piano(Box::new(p))),
            single,
        };
        SavedSound::change_of(&job, false).expect("a preset")(sound);
    }

    fn named(names: [&str; BANKS]) -> Banks {
        names.map(|n| (!n.is_empty()).then(|| n.to_string()))
    }

    fn restored(sound: &SavedSound, refs: [&str; BANKS]) -> Banks {
        let program = named(["prog-a", "prog-b", "", "", ""]);
        restored_sounds(sound, program, |_| named(refs))
    }

    #[test]
    fn a_single_layer_preset_gives_its_layer_a_sound_to_that_layer_only() {
        let mut sound = SavedSound::default();
        piano(Some(LayerId::PianoB), &mut sound);
        let got = restored(&sound, ["file-a", "file-b", "", "", ""]);
        assert_eq!(got, named(["prog-a", "file-a", "", "", ""]));
        // A section load leaves a disabled layer's bank alone.
        let mut sound = SavedSound::default();
        piano(None, &mut sound);
        let got = restored(&sound, ["file-a", "file-b", "", "", ""]);
        assert_eq!(got, named(["file-a", "prog-b", "", "", ""]));
    }

    #[test]
    fn a_later_preset_replaces_a_hand_pick_and_an_earlier_one_does_not() {
        let mut sound = SavedSound {
            banks: named(["pick-a", "pick-b", "", "", ""]),
            ..Default::default()
        };
        piano(None, &mut sound);
        let got = restored(&sound, ["file-a", "file-b", "", "", ""]);
        assert_eq!(got, named(["file-a", "pick-b", "", "", ""]));
        // A preset whose sound the library does not hold leaves the pick, as the load did.
        let got = restored(&sound, [""; BANKS]);
        assert_eq!(got, named(["pick-a", "pick-b", "", "", ""]));
        // A second load of the section keeps that.
        piano(None, &mut sound);
        assert_eq!(restored(&sound, [""; BANKS]), got);
        sound.banks[0] = Some("after".into());
        let got = restored(&sound, ["file-a", "", "", "", ""]);
        assert_eq!(got, named(["after", "pick-b", "", "", ""]));
    }
}
