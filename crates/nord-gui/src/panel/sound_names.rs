//! The sound name shown for each Piano and Synth layer.

use super::Stage4PanelState;

impl Stage4PanelState {
    /// Forgets the sample name of Synth layer `layer` (Layer Init drops its sample).
    pub fn clear_sample_name(&mut self, layer: usize) {
        match layer {
            0 => self.loaded_sample_name = None,
            n => self.loaded_sample_bc_names[(n - 1).min(1)] = None,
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
        p.clear_sample_name(1);
        assert_eq!(p.sample_name(0), Some("A"));
        assert_eq!(p.sample_name(1), None);
        assert_eq!(p.sample_name(2), Some("C"));
    }
}
