//! The sound name shown for each Piano and Synth layer.

use super::Stage4PanelState;

/// The sound names as they were before a preset load.
#[derive(Debug, Clone)]
pub struct PresetUndo {
    piano: [Option<String>; 2],
    sample: [Option<String>; 3],
    /// `edit_count` right after the load was sent.
    edits: Option<u32>,
    /// `recall_seq` then: a Recall takes the Undo slot without counting as an edit.
    recall: u64,
}

impl Stage4PanelState {
    /// Forgets the sample name of Synth layer `layer` (Layer Init drops its sample), keeping it
    /// for an Undo. `edits` is the handle's `edit_count` right after the Init.
    pub fn clear_sample_name(&mut self, layer: usize, edits: u32) {
        let name = self.sample_name_slot(layer).take();
        self.init_dropped_name = name.map(|n| (layer, n, edits));
    }

    /// Call before sending Undo: brings the dropped name back when the Layer Init is still the
    /// last edit, which is the one Undo (a single level) reverts.
    pub fn restore_sample_name(&mut self, edits: u32) {
        match self.init_dropped_name.take() {
            Some((layer, name, at)) if at == edits => *self.sample_name_slot(layer) = Some(name),
            _ => {}
        }
    }

    /// Call before a preset load changes the panel.
    pub(crate) fn keep_preset_undo(&mut self) {
        let [b, c] = self.loaded_sample_bc_names.clone();
        self.preset_undo = Some(PresetUndo {
            piano: [
                self.loaded_piano_name.clone(),
                self.loaded_piano_b_name.clone(),
            ],
            sample: [self.loaded_sample_name.clone(), b, c],
            edits: None,
            recall: self.program_ui.recall_seq,
        });
    }

    /// Call right after the load was sent, with the handle's `edit_count`.
    pub fn seal_preset_undo(&mut self, edits: u32) {
        if let Some(undo) = &mut self.preset_undo {
            undo.edits = Some(edits);
        }
    }

    /// Brings the names back when the preset load is still the last edit; `true` if it was.
    pub fn undo_preset_names(&mut self, edits: u32) -> bool {
        let Some(undo) = self.preset_undo.take() else {
            return false;
        };
        if undo.edits != Some(edits) || undo.recall != self.program_ui.recall_seq {
            return false;
        }
        self.preset_undone_at = crate::panel::ui_state::next_order();
        [self.loaded_piano_name, self.loaded_piano_b_name] = undo.piano;
        let [a, b, c] = undo.sample;
        self.loaded_sample_name = a;
        self.loaded_sample_bc_names = [b, c];
        true
    }

    fn sample_name_slot(&mut self, layer: usize) -> &mut Option<String> {
        match layer {
            0 => &mut self.loaded_sample_name,
            n => &mut self.loaded_sample_bc_names[(n - 1).min(1)],
        }
    }

    /// Name of the sound loaded on Piano layer `layer` (0 = A, else B).
    pub fn piano_name(&self, layer: usize) -> Option<&str> {
        match layer {
            0 => self.loaded_piano_name.as_deref(),
            _ => self.loaded_piano_b_name.as_deref(),
        }
    }

    /// Name of the sample loaded on Synth layer `layer` (0 = A, 1 = B, else C).
    pub fn sample_name(&self, layer: usize) -> Option<&str> {
        match layer {
            0 => self.loaded_sample_name.as_deref(),
            n => self.loaded_sample_bc_names[(n - 1).min(1)].as_deref(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clearing_a_sample_name_touches_only_that_layer() {
        let mut p = Stage4PanelState {
            loaded_sample_name: Some("A".into()),
            loaded_sample_bc_names: [Some("B".into()), Some("C".into())],
            ..Default::default()
        };
        p.clear_sample_name(1, 7);
        assert_eq!(p.sample_name(0), Some("A"));
        assert_eq!(p.sample_name(1), None);
        assert_eq!(p.sample_name(2), Some("C"));
    }

    #[test]
    fn undo_brings_the_name_back_only_while_the_init_is_the_last_edit() {
        let mut p = Stage4PanelState {
            loaded_sample_name: Some("Flute".into()),
            ..Default::default()
        };
        p.clear_sample_name(0, 3);
        p.restore_sample_name(3);
        assert_eq!(p.sample_name(0), Some("Flute"));

        p.clear_sample_name(0, 4);
        p.restore_sample_name(5);
        assert_eq!(p.sample_name(0), None, "a later edit owns the Undo slot");
    }
}
