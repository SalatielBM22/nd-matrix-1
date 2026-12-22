//! Shared instrument panel state, computer-keyboard playing, and program/menu state models.
//!
//! All rendering is performed by [`crate::modern_ui`]; this module holds the shared
//! [`Stage4PanelState`], per-section UI state models (`ui_state`), program/catalog models
//! (`bay_program`), piano model names (`piano_models`), and physical computer-keyboard input
//! (`computer_kb`).

#![allow(dead_code)]

pub(crate) mod bay_program;
pub mod computer_kb;
pub mod computer_keys;
pub(crate) mod kb_zone;
mod organ_layer;
pub(crate) mod piano_logic;
mod piano_mirror;
pub mod piano_models;
mod preset_sync;
pub(crate) mod section_edit;
mod sound_names;
mod state;
pub mod ui_state;

mod prelude {
    pub use super::state::Stage4PanelState;
    pub use nord_core::organ::{OrganModel, RotarySpeed, ScannerMode};
    pub use nord_core::piano::{PianoCategory, PianoTimbre, VelocityTouch};
}

pub mod ctl {
    use nord_panel::behaviour::ButtonTracker;
    use std::collections::HashMap;

    /// Gesture state machines keyed by control id.
    pub type Trackers = HashMap<String, ButtonTracker>;
}

pub use bay_program::catalog::LoadRequest;
pub use bay_program::fw_messages::FwMessage;
pub use state::Stage4PanelState;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn default_panel_state_is_ready_for_modern_ui() {
        let s = Stage4PanelState::default();
        assert_eq!(s.prog_id, "A:11");
        assert!(s.organ_a_active);
        assert!(s.piano_a_active);
    }
}
