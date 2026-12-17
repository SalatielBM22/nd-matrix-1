//! ND Matrix 1 Modern Responsive Pro-VST UI Shell.
//!
//! Mirrors `docs/mockups/modern-vst-ui.html`:
//! - Unified Top Command Bar (`M1` badge, Preset Pill + Favorite + New + Save, BPM, Responsive
//!   Auto/Inline/2x2/Tabs switcher, Master + Stereo Meter, Setup/Ready, Settings, Panic)
//! - Morph, Scene I/II, Live 1-8, Split, and Transpose Ribbon
//! - Responsive 4-bay console (`Organ`, `Piano`, `Synth`, `Effects`)
//! - Collapsible Performance Footer (Wheels / 2D XY Pad + 4-Zone Keybed)
//! - In-Window Preset Browser, Save Modal, 10-Section Settings Sidebar, and First-Run Setup Wizard

pub mod bays;
pub mod footer;
pub mod overlays;
pub mod persist;
pub mod state;
pub mod theme;
pub mod widgets;

pub use state::{EffectiveLayout, LayoutMode, ModernUiState, SectionTab};
pub use theme::{apply_modern_visuals, m1_window_icon};

use crate::audio::{AudioCommand, AudioHandle, ProgramEdit, SplitCfg};
use crate::library::BackupLibraryState;
use crate::os_update_panel::OsUpdatePanel;
use crate::panel::Stage4PanelState;
use egui::{Color32, CornerRadius, Stroke, Ui, Vec2};
use nord_core::midi::MidiEvent;
use nord_core::morph::{CrossfadeWidth, MorphSource};
use theme::{
    dim_accent, ACCENT_FX, ACCENT_GOLD, ACCENT_MORPH, ACCENT_ORGAN, ACCENT_PIANO, ACCENT_SYNTH,
    ACCENT_WARN, BG_CHASSIS, BG_INSET, BG_SURFACE, BORDER_STRONG, BORDER_SUBTLE, TEXT_MUTED,
    TEXT_PRIMARY,
};
use widgets::{arc_knob, chip_button, m1_badge};

/// Renders the complete ND Matrix 1 Modern Responsive VST UI.
pub fn render_modern_ui(
    ctx: &egui::Context,
    state: &mut Stage4PanelState,
    modern: &mut ModernUiState,
    audio: &AudioHandle,
    library: &mut BackupLibraryState,
    os_update: &mut OsUpdatePanel,
) {
    // Global keyboard shortcuts: Ctrl+K Preset Browser, Ctrl+S Save Preset, Escape closes overlays.
    ctx.input(|i| {
        if i.modifiers.command && i.key_pressed(egui::Key::K) {
            modern.browser_open = !modern.browser_open;
        }
        if i.modifiers.command && i.key_pressed(egui::Key::S) {
            modern.save_modal_open = true;
            modern.save_name = state.prog_title.clone();
        }
        if i.key_pressed(egui::Key::Escape) {
            modern.browser_open = false;
            modern.save_modal_open = false;
            modern.settings_open = false;
            if os_update.is_loaded() {
                modern.setup_wizard_open = false;
            }
        }
    });

    let avail_w = ctx.screen_rect().width();
    let eff = modern.layout.effective(avail_w);
    let fw_ok = os_update.is_loaded();
    let bank_ok = library.archive.is_some();

    // 1. Top Command Bar
    egui::TopBottomPanel::top("ndm1_top_bar")
        .frame(
            egui::Frame::NONE
                .fill(Color32::from_rgb(19, 23, 34))
                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                .inner_margin(egui::Margin::symmetric(10, 5)),
        )
        .show(ctx, |ui| {
            render_top_bar(ui, state, modern, audio, avail_w, eff, fw_ok && bank_ok);
        });

    // 1b. Optional Setup Needed Banner (when wizard was dismissed before loading both)
    let show_banner =
        !(modern.setup_wizard_open || modern.setup_banner_dismissed || (fw_ok && bank_ok));
    if show_banner {
        egui::TopBottomPanel::top("ndm1_setup_banner")
            .frame(
                egui::Frame::NONE
                    .fill(dim_accent(ACCENT_ORGAN, 28))
                    .stroke(Stroke::new(1.0_f32, dim_accent(ACCENT_ORGAN, 85)))
                    .inner_margin(egui::Margin::symmetric(12, 4)),
            )
            .show(ctx, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        egui::RichText::new("Setup Needed")
                            .size(9.5)
                            .strong()
                            .color(ACCENT_ORGAN),
                    );
                    let msg = if !fw_ok {
                        "Load your Firmware updater & .ns4b Sound Bank in Quick Setup for full DSP & Piano samples."
                    } else {
                        "Firmware loaded! Load a .ns4b Sound Bank to unlock Piano samples & Factory Programs."
                    };
                    ui.label(egui::RichText::new(msg).size(10.0).color(TEXT_PRIMARY));
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("X").clicked() {
                            modern.setup_banner_dismissed = true;
                        }
                        if ui
                            .add(
                                egui::Button::new(
                                    egui::RichText::new("Open Quick Setup")
                                        .size(9.5)
                                        .strong()
                                        .color(Color32::from_rgb(9, 11, 16)),
                                )
                                .fill(ACCENT_PIANO),
                            )
                            .clicked()
                        {
                            modern.setup_wizard_open = true;
                        }
                    });
                });
            });
    }

    // 2. Morph, Scene, Live, Split & Transpose Ribbon
    egui::TopBottomPanel::top("ndm1_morph_ribbon")
        .frame(
            egui::Frame::NONE
                .fill(Color32::from_rgb(17, 21, 32))
                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                .inner_margin(egui::Margin::symmetric(10, 4)),
        )
        .show(ctx, |ui| {
            render_morph_ribbon(ui, state, modern, audio);
        });

    // 4. Collapsible Performance Footer (Wheels / XY Pad + 4-Zone Keybed)
    egui::TopBottomPanel::bottom("ndm1_perf_footer")
        .frame(
            egui::Frame::NONE
                .fill(Color32::from_rgb(15, 19, 28))
                .stroke(Stroke::new(1.0_f32, BORDER_SUBTLE))
                .inner_margin(egui::Margin::symmetric(10, 5)),
        )
        .show(ctx, |ui| {
            footer::render_footer(ui, state, modern, audio);
        });

    // 3. Responsive 4-Bay Studio Console
    egui::CentralPanel::default()
        .frame(
            egui::Frame::NONE
                .fill(BG_CHASSIS)
                .inner_margin(egui::Margin::symmetric(10, 8)),
        )
        .show(ctx, |ui| {
            if eff == EffectiveLayout::Compact {
                ui.horizontal(|ui| {
                    for (lbl, tab, col) in [
                        ("Organ", SectionTab::Organ, ACCENT_ORGAN),
                        ("Piano", SectionTab::Piano, ACCENT_PIANO),
                        ("Synth", SectionTab::Synth, ACCENT_SYNTH),
                        ("Effects", SectionTab::Effects, ACCENT_FX),
                    ] {
                        if chip_button(ui, lbl, modern.active_section_tab == tab, col).clicked() {
                            modern.active_section_tab = tab;
                        }
                    }
                });
                ui.add_space(6.0);
            }

            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| match eff {
                    EffectiveLayout::Inline => {
                        ui.columns(4, |cols| {
                            bays::render_organ_bay(&mut cols[0], state, modern, audio);
                            bays::render_piano_bay(&mut cols[1], state, modern, audio, library);
                            bays::render_synth_bay(&mut cols[2], state, modern, audio);
                            bays::render_effects_bay(&mut cols[3], state, modern, audio);
                        });
                    }
                    EffectiveLayout::Stacked => {
                        ui.columns(2, |cols| {
                            bays::render_organ_bay(&mut cols[0], state, modern, audio);
                            bays::render_piano_bay(&mut cols[1], state, modern, audio, library);
                        });
                        ui.add_space(7.0);
                        ui.columns(2, |cols| {
                            bays::render_synth_bay(&mut cols[0], state, modern, audio);
                            bays::render_effects_bay(&mut cols[1], state, modern, audio);
                        });
                    }
                    EffectiveLayout::Compact => match modern.active_section_tab {
                        SectionTab::Organ => bays::render_organ_bay(ui, state, modern, audio),
                        SectionTab::Piano => {
                            bays::render_piano_bay(ui, state, modern, audio, library)
                        }
                        SectionTab::Synth => bays::render_synth_bay(ui, state, modern, audio),
                        SectionTab::Effects => bays::render_effects_bay(ui, state, modern, audio),
                    },
                });
        });

    // 5. In-Window Overlays
    overlays::render_preset_browser(ctx, state, modern, audio, library);
    overlays::render_save_modal(ctx, state, modern);
    overlays::render_settings_drawer(ctx, modern, audio, library, os_update);
    overlays::render_setup_wizard(ctx, modern, audio, library, os_update);

    // 6. Floating Toast Notification
    let now = ctx.input(|i| i.time);
    if let Some(msg) = modern.active_toast(now).map(str::to_owned) {
        egui::Area::new(egui::Id::new("ndm1_toast"))
            .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-16.0, -16.0))
            .order(egui::Order::Tooltip)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(BG_SURFACE)
                    .stroke(Stroke::new(1.0_f32, ACCENT_FX))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(egui::Margin::symmetric(12, 6))
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(msg)
                                .size(10.5)
                                .strong()
                                .color(TEXT_PRIMARY),
                        );
                    });
            });
    }
}

fn render_top_bar(
    ui: &mut Ui,
    state: &mut Stage4PanelState,
    modern: &mut ModernUiState,
    audio: &AudioHandle,
    avail_w: f32,
    eff: EffectiveLayout,
    all_ready: bool,
) {
    let now = ui.ctx().input(|i| i.time);
    ui.horizontal_wrapped(|ui| {
        // Brand: Black M1 + ND MATRIX 1
        m1_badge(ui, 24.0);
        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 0.0;
            ui.label(egui::RichText::new("ND MATRIX 1").size(11.0).strong());
            ui.label(
                egui::RichText::new("STUDIO ENGINE")
                    .size(7.5)
                    .color(TEXT_MUTED),
            );
        });
        ui.separator();

        // Preset Pill + Favorite + New + Save
        let dirty_prefix = if modern.dirty { "* " } else { "" };
        let preset_txt = format!("{}  {}{}", state.prog_id, dirty_prefix, state.prog_title);
        if ui
            .add_sized(
                [210.0, 24.0],
                egui::Button::new(
                    egui::RichText::new(preset_txt)
                        .size(10.5)
                        .color(TEXT_PRIMARY),
                )
                .fill(BG_INSET)
                .stroke(Stroke::new(1.0_f32, BORDER_STRONG))
                .corner_radius(CornerRadius::same(5)),
            )
            .on_hover_text("Open In-Window Preset Browser (Ctrl+K)")
            .clicked()
        {
            modern.browser_open = !modern.browser_open;
        }
        let is_fav = modern.is_favorite(&state.prog_id);
        if ui
            .add(
                egui::Button::new(
                    egui::RichText::new(if is_fav { "*" } else { "o" })
                        .size(11.0)
                        .strong()
                        .color(if is_fav { ACCENT_GOLD } else { TEXT_MUTED }),
                )
                .min_size(Vec2::new(24.0, 24.0)),
            )
            .on_hover_text("Toggle Favorite")
            .clicked()
        {
            let added = modern.toggle_favorite(&state.prog_id);
            modern.show_toast(
                if added {
                    "Added to Favorites"
                } else {
                    "Removed from Favorites"
                },
                now,
            );
        }
        if ui.button("+ New").clicked() {
            state.prog_id = "NEW".to_string();
            state.prog_title = "Init Program".to_string();
            modern.dirty = true;
            modern.show_toast("Initialized blank preset", now);
        }
        if ui.button("Save").clicked() {
            modern.save_modal_open = true;
            modern.save_name = state.prog_title.clone();
        }
        if ui
            .button("Undo")
            .on_hover_text("Undo last program edit")
            .clicked()
        {
            audio.send_command(AudioCommand::Program(ProgramEdit::Undo));
            modern.show_toast("Undo", now);
        }
        ui.separator();

        // Master Clock
        if ui
            .add(
                egui::DragValue::new(&mut modern.bpm)
                    .range(30.0..=300.0)
                    .speed(0.5)
                    .prefix("CLK ")
                    .fixed_decimals(0),
            )
            .changed()
        {
            audio.send_command(AudioCommand::Program(ProgramEdit::MasterBpm(modern.bpm)));
        }
        if chip_button(ui, "Sync", modern.daw_sync, ACCENT_PIANO).clicked() {
            modern.daw_sync = !modern.daw_sync;
        }
        if chip_button(ui, "Ped", modern.pedal_tap, ACCENT_PIANO).clicked() {
            modern.pedal_tap = !modern.pedal_tap;
            audio.send_command(AudioCommand::Program(ProgramEdit::PedalTap(
                modern.pedal_tap,
            )));
        }
        ui.separator();

        // Responsive Layout Switcher
        for (lbl, mode) in [
            ("Auto", LayoutMode::Auto),
            ("Inline", LayoutMode::Inline),
            ("2x2", LayoutMode::Stacked),
            ("Tabs", LayoutMode::Compact),
        ] {
            if chip_button(ui, lbl, modern.layout == mode, ACCENT_PIANO).clicked() {
                modern.layout = mode;
            }
        }
        ui.label(
            egui::RichText::new(format!("{}px · {}", avail_w.round() as u32, eff.label()))
                .size(8.5)
                .monospace()
                .color(TEXT_MUTED),
        );

        // Right-aligned Master Level, Setup, Settings, Panic
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            if ui
                .add(
                    egui::Button::new(egui::RichText::new("!").strong().color(ACCENT_WARN))
                        .min_size(Vec2::new(24.0, 24.0)),
                )
                .on_hover_text("All Notes Off (Panic)")
                .clicked()
            {
                audio.send_keyboard_midi(MidiEvent::ControlChange {
                    channel: 0,
                    controller: nord_core::midi::cc::ALL_NOTES_OFF,
                    value: 0,
                });
                modern.show_toast("All Notes Off (Panic)", now);
            }
            if ui
                .add(egui::Button::new("Settings").min_size(Vec2::new(54.0, 24.0)))
                .clicked()
            {
                modern.settings_open = !modern.settings_open;
            }
            let (setup_lbl, setup_col) = if all_ready {
                ("Ready", ACCENT_FX)
            } else {
                ("Setup", ACCENT_ORGAN)
            };
            if chip_button(ui, setup_lbl, true, setup_col).clicked() {
                modern.setup_wizard_open = true;
            }
            if arc_knob(
                ui,
                "",
                &mut state.master_volume,
                0.0,
                1.0,
                0.85,
                "%",
                TEXT_PRIMARY,
                22.0,
                false,
            ) {
                audio.send_command(AudioCommand::SetMasterVolume(state.master_volume));
            }
        });
    });
}

fn render_morph_ribbon(
    ui: &mut Ui,
    state: &mut Stage4PanelState,
    modern: &mut ModernUiState,
    audio: &AudioHandle,
) {
    ui.horizontal_wrapped(|ui| {
        ui.label(
            egui::RichText::new("MORPH")
                .size(8.5)
                .strong()
                .color(TEXT_MUTED),
        );
        for (idx, lbl) in [(0u8, "Mod Wheel"), (1, "Aftertouch"), (2, "Ctrl Pedal")] {
            let active = modern.morph_assign_source == Some(idx);
            if chip_button(ui, lbl, active, ACCENT_MORPH).clicked() {
                modern.morph_assign_source = if active { None } else { Some(idx) };
                state.morph_wheel_active = modern.morph_assign_source == Some(0);
                state.morph_at_active = modern.morph_assign_source == Some(1);
                state.morph_ctrl_active = modern.morph_assign_source == Some(2);
            }
        }
        if let Some(src_idx) = modern.morph_assign_source {
            if chip_button(ui, "Clear", false, ACCENT_WARN).clicked() {
                let src = match src_idx {
                    0 => MorphSource::ModWheel,
                    1 => MorphSource::Aftertouch,
                    _ => MorphSource::ControlPedal,
                };
                audio.send_command(AudioCommand::Program(ProgramEdit::ClearMorph(src)));
                modern.morph_assign_source = None;
                state.morph_wheel_active = false;
                state.morph_at_active = false;
                state.morph_ctrl_active = false;
            }
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Transpose
            if ui.small_button("+").clicked() {
                modern.transpose = (modern.transpose + 1).clamp(-6, 6);
                audio.send_command(AudioCommand::Program(ProgramEdit::Transpose(
                    modern.transpose,
                )));
            }
            ui.label(
                egui::RichText::new(format!("{:+} st", modern.transpose))
                    .size(9.5)
                    .monospace()
                    .color(TEXT_PRIMARY),
            );
            if ui.small_button("-").clicked() {
                modern.transpose = (modern.transpose - 1).clamp(-6, 6);
                audio.send_command(AudioCommand::Program(ProgramEdit::Transpose(
                    modern.transpose,
                )));
            }
            ui.label(
                egui::RichText::new("TRANSP")
                    .size(8.5)
                    .strong()
                    .color(TEXT_MUTED),
            );

            // Split
            if chip_button(ui, "C3 · C4 · C5", state.split_active, ACCENT_PIANO).clicked() {
                state.split_active = !state.split_active;
                audio.send_command(AudioCommand::Program(ProgramEdit::Split(SplitCfg {
                    on: state.split_active,
                    enabled: [true, true, true],
                    notes: [48, 60, 72],
                    xfade: [CrossfadeWidth::Off; 3],
                })));
            }
            ui.label(
                egui::RichText::new("SPLIT")
                    .size(8.5)
                    .strong()
                    .color(TEXT_MUTED),
            );

            // Scene I / II
            if chip_button(ui, "II", modern.scene_ii, ACCENT_PIANO).clicked() {
                modern.scene_ii = true;
                audio.send_command(AudioCommand::Program(ProgramEdit::LayerScene2(true)));
            }
            if chip_button(ui, "I", !modern.scene_ii, ACCENT_PIANO).clicked() {
                modern.scene_ii = false;
                audio.send_command(AudioCommand::Program(ProgramEdit::LayerScene2(false)));
            }
            ui.label(
                egui::RichText::new("SCENE")
                    .size(8.5)
                    .strong()
                    .color(TEXT_MUTED),
            );

            // Live 1..8
            if modern.live_mode {
                for slot in (0..8u8).rev() {
                    if chip_button(
                        ui,
                        &format!("{}", slot + 1),
                        modern.live_slot == slot,
                        ACCENT_ORGAN,
                    )
                    .clicked()
                    {
                        modern.live_slot = slot;
                    }
                }
            }
            if chip_button(ui, "LIVE", modern.live_mode, ACCENT_ORGAN).clicked() {
                modern.live_mode = !modern.live_mode;
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_modern_ui_renders_across_all_responsive_widths() {
        let ctx = egui::Context::default();
        apply_modern_visuals(&ctx);
        let (audio, _rx) = AudioHandle::new();
        let mut state = Stage4PanelState::default();
        let mut modern = ModernUiState::new(true);
        let mut library = BackupLibraryState::new();
        let mut os_update = OsUpdatePanel::new(None, None);

        for width in [1600.0_f32, 1280.0, 720.0] {
            let raw = egui::RawInput {
                screen_rect: Some(egui::Rect::from_min_size(
                    egui::Pos2::ZERO,
                    Vec2::new(width, 900.0),
                )),
                ..Default::default()
            };
            let _ = ctx.run(raw, |ctx| {
                render_modern_ui(
                    ctx,
                    &mut state,
                    &mut modern,
                    &audio,
                    &mut library,
                    &mut os_update,
                );
            });
        }
    }
}
