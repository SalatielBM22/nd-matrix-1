//! The controls of one layer column: select and on/off buttons (issue #969, D487) and Layer Init.

use super::layer_button;
use crate::audio::AudioHandle;
use crate::modern_ui::layer_ops;
use crate::modern_ui::widgets;
use crate::modern_ui::zones::{LayerKb, Section};
use crate::panel::Stage4PanelState;
use egui::{Color32, Ui};

/// Controls above a layer's fader: the letter gives the layer the focus (lit = the bay edits it),
/// the power button under it turns the layer on and off. Returns whether power was toggled; `on`
/// is already flipped then.
pub(super) fn layer_controls(
    ui: &mut Ui,
    label: &str,
    on: &mut bool,
    kb: &mut LayerKb,
    section: Section,
    layer: usize,
    accent: Color32,
) -> bool {
    let focused = kb.focus(section) == layer;
    if layer_button(ui, label, focused, accent)
        .on_hover_text(format!("Select layer {label}"))
        .clicked()
    {
        kb.select_layer(section, layer);
    }
    widgets::mini_power_button(ui, on, accent)
        .on_hover_text(format!("Turn layer {label} on/off"))
        .clicked()
}

/// Reset chip of a section strip: Layer Init of the focused layer (manual p.43, Sound Init).
pub(super) fn init_chip(
    ui: &mut Ui,
    state: &mut Stage4PanelState,
    audio: &AudioHandle,
    section: Section,
    focus: usize,
    accent: Color32,
) -> bool {
    let hint = match section {
        Section::Organ => "Layer Init: reset both Organ layers",
        _ => "Layer Init: reset the focused layer",
    };
    let clicked = widgets::chip_button(ui, "Init", false, accent)
        .on_hover_text(hint)
        .clicked();
    // A full command queue rejects the edit: then nothing changes on screen either.
    let queued = clicked
        && audio.send_command(crate::audio::AudioCommand::Program(
            crate::audio::ProgramEdit::LayerInit(layer_ops::init_target(section, focus)),
        ));
    // Layer Init drops a Synth layer's sample (Piano layers keep their sound).
    if queued && section == Section::Synth {
        state.clear_sample_name(focus, audio.edit_count());
    }
    queued
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_letter_selects_and_the_power_button_toggles() {
        let ctx = egui::Context::default();
        let mut kb = LayerKb::default();
        let mut on = false;
        let mut origin = egui::Pos2::ZERO;
        let mut gap = 0.0;
        let mut frame = |events: Vec<egui::Event>, kb: &mut LayerKb, on: &mut bool| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut toggled = false;
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    origin = ui.cursor().min;
                    gap = ui.spacing().item_spacing.y;
                    toggled |= layer_controls(ui, "B", on, kb, Section::Piano, 1, Color32::WHITE);
                });
            });
            (origin, gap, toggled)
        };
        let click = |pos| {
            let button = |pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: Default::default(),
            };
            vec![egui::Event::PointerMoved(pos), button(true), button(false)]
        };
        let (at, gap, _) = frame(Vec::new(), &mut kb, &mut on);

        let (_, _, toggled) = frame(click(at + egui::vec2(10.0, 9.0)), &mut kb, &mut on);
        assert_eq!(kb.focus(Section::Piano), 1);
        assert!(!on && !toggled, "selecting leaves the layer off");

        kb.select_layer(Section::Piano, 0);
        let power = at + egui::vec2(9.0, 18.0 + gap + 9.0);
        let (_, _, toggled) = frame(click(power), &mut kb, &mut on);
        assert!(on && toggled);
        assert_eq!(kb.focus(Section::Piano), 0, "toggling keeps the focus");
    }

    #[test]
    fn layer_init_forgets_the_dropped_synth_sample() {
        let ctx = egui::Context::default();
        let (audio, rx) = AudioHandle::new();
        let mut state = Stage4PanelState {
            loaded_sample_bc_names: [Some("Strings".into()), None],
            ..Default::default()
        };
        let mut origin = egui::Pos2::ZERO;
        let mut frame = |events, state: &mut Stage4PanelState| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    origin = ui.cursor().min;
                    init_chip(ui, state, &audio, Section::Synth, 1, Color32::WHITE);
                });
            });
            origin
        };
        let pos = frame(Vec::new(), &mut state) + egui::vec2(6.0, 6.0);
        let button = |pressed| egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        };
        let click = vec![egui::Event::PointerMoved(pos), button(true), button(false)];
        frame(click.clone(), &mut state);
        assert_eq!(state.sample_name(1), None);

        drop(rx);
        state.loaded_sample_bc_names[0] = Some("Strings".into());
        frame(click, &mut state);
        assert_eq!(state.sample_name(1), Some("Strings"), "a rejected edit");
    }
}
