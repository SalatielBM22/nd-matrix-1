//! The 4 color-coded engine bays of the ND Matrix 1 Modern VST UI:
//! Organ (Amber), Piano (Sky), Synth (Violet with 3 sub-tabs), and Effects (Emerald).

mod effects;
pub(super) mod header;
mod organ;
mod piano;
mod synth;

pub use effects::render_effects_bay;
pub use organ::render_organ_bay;
pub use piano::render_piano_bay;
pub use synth::render_synth_bay;

use super::theme::{dim_accent, TEXT_MUTED};
use super::zones::{LayerKb, Section};
use egui::{Color32, CornerRadius, Stroke, Ui};

pub(super) fn bay_card(ui: &mut Ui, accent: Color32, add_contents: impl FnOnce(&mut Ui)) {
    let target_h = ui
        .ctx()
        .data(|d| d.get_temp::<f32>(egui::Id::new("ndm1_bay_row_height")))
        .unwrap_or(306.0)
        .max(306.0);
    let target_w = (ui.available_width() - 18.0).max(200.0);
    let resp = module_card_frame(accent).show(ui, |ui| {
        ui.set_width(target_w);
        ui.set_min_height(target_h);
        add_contents(ui);
    });
    let r = resp.response.rect;
    let bar = egui::Rect::from_min_max(
        egui::Pos2::new(r.left() + 8.0, r.top() + 0.5),
        egui::Pos2::new(r.right() - 8.0, r.top() + 2.5),
    );
    ui.painter().rect_filled(bar, CornerRadius::same(2), accent);
}

pub(super) fn module_card_frame(_accent: Color32) -> egui::Frame {
    egui::Frame::NONE
        .fill(super::theme::bg_surface())
        .stroke(Stroke::new(1.0_f32, super::theme::border_subtle()))
        .corner_radius(CornerRadius::same(9))
        .inner_margin(egui::Margin::symmetric(8, 6))
}

pub(super) fn sub_panel(ui: &mut Ui, add_contents: impl FnOnce(&mut Ui)) {
    let fill = if super::theme::is_light_mode() {
        Color32::from_rgb(241, 245, 249)
    } else {
        Color32::from_rgba_unmultiplied(11, 14, 20, 185)
    };
    egui::Frame::NONE
        .fill(fill)
        .stroke(Stroke::new(1.0_f32, super::theme::border_subtle()))
        .corner_radius(CornerRadius::same(6))
        .inner_margin(egui::Margin::symmetric(8, 5))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            add_contents(ui);
        });
}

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
    crate::modern_ui::widgets::mini_power_button(ui, on, accent)
        .on_hover_text(format!("Turn layer {label} on/off"))
        .clicked()
}

/// Crisp HTML-matched square-ish chip button (`A`, `B`, `C`), lit when `active`.
pub(super) fn layer_button(
    ui: &mut Ui,
    label: &str,
    active: bool,
    accent: Color32,
) -> egui::Response {
    let fill = if active {
        dim_accent(accent, 32)
    } else {
        super::theme::bg_inset()
    };
    let border = if active {
        accent
    } else {
        super::theme::border_subtle()
    };
    let txt = if active {
        super::theme::text_primary()
    } else {
        TEXT_MUTED
    };
    ui.add_sized(
        [20.0, 18.0],
        egui::Button::new(egui::RichText::new(label).size(9.5).strong().color(txt))
            .fill(fill)
            .stroke(Stroke::new(1.0_f32, border))
            .corner_radius(CornerRadius::same(4)),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

/// Distributes `count` knobs evenly across the full card width (`justify-content: space-around`),
/// matching the HTML mockup's centered knob rows in Filter, Mod 1/2, Delay, and Amp/EQ.
pub(super) fn spaced_knob_row(
    ui: &mut Ui,
    count: usize,
    knob_box_w: f32,
    body: impl FnOnce(&mut Ui),
) {
    let avail = ui.available_width();
    let gap = ((avail - count as f32 * knob_box_w) / (count as f32 + 1.0)).max(6.0);
    ui.horizontal(|ui| {
        ui.add_space(gap);
        ui.spacing_mut().item_spacing.x = gap;
        body(ui);
    });
}

/// HTML-matched sound selector pill (the chips are laid out first by `header::sound_header`).
pub(super) fn sound_pill_button(
    ui: &mut Ui,
    label: &str,
    accent: Color32,
    w: f32,
) -> (bool, egui::Rect) {
    let (rect, resp) = ui.allocate_exact_size(egui::vec2(w, 22.0), egui::Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    let fill = if resp.hovered() {
        super::theme::bg_surface_2()
    } else {
        super::theme::bg_inset()
    };
    let border = if resp.hovered() {
        accent
    } else {
        dim_accent(accent, 115)
    };
    p.rect(
        rect,
        CornerRadius::same(5),
        fill,
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    p.text(
        egui::Pos2::new(rect.left() + 9.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(11.0),
        super::theme::text_primary(),
    );
    // Crisp right-aligned vector down-chevron (never a literal letter 'v')
    let cx = rect.right() - 10.0;
    let cy = rect.center().y;
    let chev = [
        egui::Pos2::new(cx - 3.2, cy - 1.4),
        egui::Pos2::new(cx, cy + 1.8),
        egui::Pos2::new(cx + 3.2, cy - 1.4),
    ];
    p.add(egui::Shape::line(
        chev.to_vec(),
        Stroke::new(1.3_f32, TEXT_MUTED),
    ));
    (resp.clicked(), rect)
}

#[allow(clippy::too_many_arguments)] // one strip, each argument is a distinct control state
pub(super) fn zone_and_flags_strip(
    ui: &mut Ui,
    accent: Color32,
    octave: &mut i8,
    sustped: &mut bool,
    pstick: &mut bool,
    aux: &mut bool,
    zones: &mut u8,
    split_on: bool,
) -> (bool, bool) {
    let mut oct_changed = false;
    let mut flags_changed = false;
    // Row 1: 4 pixel-aligned Zone buttons (1 2 3 4). The zone LEDs are dark without a split
    // (`kb_zone::shown`, manual p.39) and a click keeps the set one the firmware can store.
    let lit = crate::panel::kb_zone::shown(crate::panel::kb_zone::lits_of(*zones), split_on);
    ui.allocate_ui_with_layout(
        egui::vec2(66.0, 16.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for z in 0..4u8 {
                let on = lit[z as usize];
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(15.0, 16.0), egui::Sense::click());
                let resp = resp
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(if split_on {
                        "KB Zone of the focused layer"
                    } else {
                        "KB Zone of the focused layer (zones apply once a Split is on)"
                    });
                let fill = if on { accent } else { super::theme::bg_inset() };
                let border = if on {
                    accent
                } else {
                    super::theme::border_subtle()
                };
                let txt = if on {
                    Color32::from_rgb(9, 11, 16)
                } else {
                    TEXT_MUTED
                };
                let p = ui.painter();
                p.rect(
                    rect,
                    CornerRadius::same(3),
                    fill,
                    Stroke::new(1.0_f32, border),
                    egui::StrokeKind::Inside,
                );
                p.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    format!("{}", z + 1),
                    egui::FontId::proportional(9.0),
                    txt,
                );
                if resp.clicked() {
                    *zones = super::zones::toggle_zone(*zones, z);
                    flags_changed = true;
                }
            }
        },
    );
    // Row 2: 3 pixel-aligned Pedal / Routing buttons (Sus PB Aux)
    ui.allocate_ui_with_layout(
        egui::vec2(66.0, 16.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 2.0;
            for (lbl, flag) in [("Sus", sustped), ("PB", pstick), ("Aux", aux)] {
                let active = *flag;
                let (rect, resp) =
                    ui.allocate_exact_size(egui::vec2(20.6, 16.0), egui::Sense::click());
                let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
                let fill = if active {
                    dim_accent(accent, 48)
                } else {
                    super::theme::bg_surface_2()
                };
                let border = if active {
                    accent
                } else {
                    super::theme::border_subtle()
                };
                let txt = if active {
                    super::theme::text_primary()
                } else {
                    super::theme::text_secondary()
                };
                let p = ui.painter();
                p.rect(
                    rect,
                    CornerRadius::same(3),
                    fill,
                    Stroke::new(1.0_f32, border),
                    egui::StrokeKind::Inside,
                );
                p.text(
                    rect.center(),
                    egui::Align2::CENTER_CENTER,
                    lbl,
                    egui::FontId::proportional(8.5),
                    txt,
                );
                if resp.clicked() {
                    *flag = !*flag;
                    flags_changed = true;
                }
            }
        },
    );
    ui.allocate_ui_with_layout(
        egui::vec2(66.0, 18.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            if ui
                .add_sized(
                    [18.0, 16.0],
                    egui::Button::new(egui::RichText::new("-").size(9.5).strong())
                        .fill(super::theme::bg_surface_2())
                        .corner_radius(CornerRadius::same(3)),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                *octave = (*octave - 1).clamp(-2, 2);
                oct_changed = true;
            }
            let (oct_rect, _) =
                ui.allocate_exact_size(egui::vec2(30.0, 16.0), egui::Sense::hover());
            ui.painter().text(
                oct_rect.center(),
                egui::Align2::CENTER_CENTER,
                format!("{:+}", *octave),
                egui::FontId::monospace(9.5),
                super::theme::text_primary(),
            );
            if ui
                .add_sized(
                    [18.0, 16.0],
                    egui::Button::new(egui::RichText::new("+").size(9.5).strong())
                        .fill(super::theme::bg_surface_2())
                        .corner_radius(CornerRadius::same(3)),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                *octave = (*octave + 1).clamp(-2, 2);
                oct_changed = true;
            }
        },
    );
    (oct_changed, flags_changed)
}

/// SOLO click on `section`: turns the other sections' layers off (or back on) and tells the engine
/// every layer's ON state (manual p.18, p.23, p.27).
pub(super) fn apply_solo(
    state: &mut crate::panel::Stage4PanelState,
    audio: &crate::audio::AudioHandle,
    section: super::zones::Section,
) {
    let cur = [
        state.organ_a_active,
        state.organ_b_active,
        state.piano_a_active,
        state.piano_b_active,
        state.synth_a_active,
        state.synth_b_active,
        state.synth_c_active,
    ];
    let on = super::layer_ops::solo_flags(cur, section, !super::layer_ops::is_solo(cur, section));
    [
        state.organ_a_active,
        state.organ_b_active,
        state.piano_a_active,
        state.piano_b_active,
        state.synth_a_active,
        state.synth_b_active,
        state.synth_c_active,
    ] = on;
    for (i, flag) in on.into_iter().enumerate() {
        audio.send_command(crate::audio::AudioCommand::SetLayerActive(i, flag));
    }
}

/// Reset chip of a section strip: Layer Init of the focused layer (manual p.43, Sound Init).
pub(super) fn init_chip(
    ui: &mut Ui,
    audio: &crate::audio::AudioHandle,
    section: Section,
    focus: usize,
    accent: Color32,
) -> bool {
    let hint = match section {
        super::zones::Section::Organ => "Layer Init: reset both Organ layers",
        _ => "Layer Init: reset the focused layer",
    };
    let clicked = super::widgets::chip_button(ui, "Init", false, accent)
        .on_hover_text(hint)
        .clicked();
    if clicked {
        audio.send_command(crate::audio::AudioCommand::Program(
            crate::audio::ProgramEdit::LayerInit(super::layer_ops::init_target(section, focus)),
        ));
    }
    clicked
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::AudioHandle;
    use crate::library::BackupLibraryState;
    use crate::modern_ui::state::ModernUiState;
    use crate::panel::Stage4PanelState;

    #[test]
    fn the_letter_selects_and_the_power_button_toggles() {
        let ctx = egui::Context::default();
        let mut kb = LayerKb::default();
        let mut on = false;
        let mut origin = egui::Pos2::ZERO;
        let mut frame = |events: Vec<egui::Event>, kb: &mut LayerKb, on: &mut bool| {
            let input = egui::RawInput {
                events,
                ..Default::default()
            };
            let mut toggled = false;
            let _ = ctx.run(input, |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    origin = ui.cursor().min;
                    let gap = ui.spacing().item_spacing.y;
                    toggled |= layer_controls(ui, "B", on, kb, Section::Piano, 1, Color32::WHITE);
                    ui.data_mut(|d| d.insert_temp(egui::Id::new("gap"), gap));
                });
            });
            let gap: f32 = ctx
                .data(|d| d.get_temp(egui::Id::new("gap")))
                .unwrap_or(0.0);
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
    fn all_four_bays_render_without_panicking() {
        let ctx = egui::Context::default();
        let (audio, _rx) = AudioHandle::new();
        let mut state = Stage4PanelState::default();
        let mut modern = ModernUiState::new(true);
        let library = BackupLibraryState::new();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                render_organ_bay(ui, &mut state, &mut modern, &audio);
                render_piano_bay(ui, &mut state, &mut modern, &audio, &library);
                render_synth_bay(ui, &mut state, &mut modern, &audio);
                render_effects_bay(ui, &mut state, &mut modern, &audio);
            });
        });
    }
}
