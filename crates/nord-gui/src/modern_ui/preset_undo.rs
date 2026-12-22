//! UNDO right after a Preset Library load: the engine swaps the old layers back, so the layer B / C
//! views and the sound names go back with it.

use super::layer_views::{OrganView, PianoView};
use super::state::ModernUiState;
use super::synth_view::SynthView;
use crate::panel::Stage4PanelState;

/// The layer B / C views as they were before the last preset was mirrored into them.
#[derive(Debug, Clone, Copy)]
pub struct ViewsBefore {
    organ: OrganView,
    piano: PianoView,
    synth: [SynthView; 2],
}

impl ModernUiState {
    pub(super) fn keep_views(&mut self) {
        self.views_before_preset = Some(ViewsBefore {
            organ: self.organ_view_b,
            piano: self.piano_view_b,
            synth: self.synth_view,
        });
    }

    /// Call before sending UNDO, with the handle's `edit_count`. Does nothing unless the preset
    /// load is still the last edit, which is the one UNDO (a single level) reverts.
    pub fn undo_preset_views(&mut self, state: &mut Stage4PanelState, edits: u32) {
        if !state.undo_preset_names(edits) {
            return;
        }
        if let Some(before) = self.views_before_preset.take() {
            self.organ_view_b = before.organ;
            self.piano_view_b = before.piano;
            for (view, old) in self.synth_view.iter_mut().zip(before.synth) {
                // The open tab is where the user is looking, not part of the sound.
                *view = SynthView {
                    tabs: view.tabs,
                    ..old
                };
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use nord_core::cbin::{OrganPresetDecoded, SectionPreset};
    use nord_core::organ::OrganModel;

    #[test]
    fn undo_restores_b_views_and_names_only_while_the_load_is_the_last_edit() {
        let mut state = Stage4PanelState {
            loaded_piano_b_name: Some("Old".into()),
            ..Default::default()
        };
        let mut modern = ModernUiState::new(true);
        let mut o = OrganPresetDecoded::default();
        o.model_b = OrganModel::Vox;
        let preset = SectionPreset::Organ(Box::new(o));
        let before = modern.organ_view_b.model;
        for (undo_at, expected) in [(9, OrganModel::Vox), (5, before)] {
            state.apply_section_preset(&preset, None);
            state.seal_preset_undo(5);
            modern.organ_view_b.model = before;
            modern.sync_program(&mut state);
            state.loaded_piano_b_name = Some("New".into());
            modern.undo_preset_views(&mut state, undo_at);
            assert_eq!(modern.organ_view_b.model, expected);
        }
        assert_eq!(
            state.piano_name(1),
            Some("New"),
            "the name before the second load"
        );
    }
}
