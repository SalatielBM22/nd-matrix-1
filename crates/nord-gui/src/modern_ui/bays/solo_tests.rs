//! SOLO chip of the Organ and Synth strips: the commands it sends must mute the other layers in
//! the engine, not only repaint the panel (TD-19).

use super::apply_solo;
use crate::audio::{apply_audio_command, AudioHandle};
use crate::modern_ui::zones::Section;
use crate::panel::Stage4PanelState;
use nord_core::engine::Stage4Engine;

/// Engine scene masks after SOLO on `section`, starting with all 7 layers on.
fn masks_after_solo(section: Section) -> (u8, u8) {
    let (audio, rx) = AudioHandle::new();
    let mut state = Stage4PanelState {
        organ_a_active: true,
        organ_b_active: true,
        piano_a_active: true,
        piano_b_active: true,
        synth_a_active: true,
        synth_b_active: true,
        synth_c_active: true,
        ..Default::default()
    };
    let mut engine = Stage4Engine::new(48_000.0);
    engine.scene.scene_1_mask = 0x7F;
    engine.scene.scene_2_mask = 0x7F;
    apply_solo(&mut state, &audio, section);
    let mut master = 0.85;
    for cmd in rx.try_iter() {
        apply_audio_command(cmd, &mut engine, &mut master);
    }
    (engine.scene.scene_1_mask, engine.scene.scene_2_mask)
}

#[test]
fn organ_solo_leaves_only_the_organ_layers_in_the_engine() {
    assert_eq!(masks_after_solo(Section::Organ), (0b000_0011, 0b000_0011));
}

#[test]
fn synth_solo_leaves_only_the_synth_layers_in_the_engine() {
    assert_eq!(masks_after_solo(Section::Synth), (0b111_0000, 0b111_0000));
}
