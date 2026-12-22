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
pub mod drop;
pub mod footer;
pub mod fx_focus;
pub mod fx_modes;
pub mod layer_ops;
pub mod layer_views;
pub mod overlays;
pub mod persist;
pub mod preset_undo;
mod program_mirror;
pub mod shared_prefs;
pub mod shortcuts;
pub mod state;
pub mod synth_tabs;
pub mod synth_view;
pub mod theme;
pub mod widgets;
pub mod zones;

pub use state::{EffectiveLayout, LayoutMode, ModernUiState, SectionTab};
pub use theme::{apply_modern_visuals, m1_window_icon};

use crate::audio::{AudioCommand, AudioHandle, ProgramEdit};
use crate::library::BackupLibraryState;
use crate::os_update_panel::OsUpdatePanel;
use crate::panel::Stage4PanelState;
use egui::{Color32, CornerRadius, Stroke, Ui, Vec2};
use nord_core::midi::MidiEvent;
use nord_core::morph::MorphSource;
use theme::{ACCENT_FX, ACCENT_ORGAN, ACCENT_PIANO, ACCENT_SYNTH, ACCENT_WARN, TEXT_MUTED};
use widgets::{
    arc_knob, chip_button, close_icon_button, gear_button, m1_badge, morph_capsule_pill,
    star_button, step_arrow_button, undo_icon_button,
};

/// Renders the complete ND Matrix 1 Modern Responsive VST UI.
pub fn render_modern_ui(
    ctx: &egui::Context,
    state: &mut Stage4PanelState,
    modern: &mut ModernUiState,
    audio: &AudioHandle,
    library: &mut BackupLibraryState,
    os_update: &mut OsUpdatePanel,
) {
    ctx.set_zoom_factor(
        modern
            .ui_scale
            .clamp(shortcuts::SCALE_RANGE.0, shortcuts::SCALE_RANGE.1),
    );
    if theme::is_light_mode() != modern.light_mode {
        theme::apply_modern_visuals_mode(ctx, modern.light_mode);
    }

    shortcuts::handle(ctx, state, modern, os_update.is_loaded());
    modern.sync_program(state);

    let avail_w = ctx.screen_rect().width();
    let eff = modern.layout.effective(avail_w);
    let now = ctx.input(|i| i.time);
    overlays::poll_pending_file_pick(ctx, modern, library, os_update, now);
    drop::handle_dropped_files(ctx, state, modern, audio, library, os_update);
    modern.toast_load_errors(&mut library.load_errors, now);
    let fw_ok = os_update.is_loaded();
    let bank_ok = library.archive.is_some();

    // 1. Top Command Bar
    let topbar_fill = if modern.light_mode {
        Color32::from_rgb(248, 250, 252)
    } else {
        Color32::from_rgb(19, 23, 34)
    };
    egui::TopBottomPanel::top("ndm1_top_bar")
        .frame(
            egui::Frame::NONE
                .fill(topbar_fill)
                .stroke(Stroke::new(1.0_f32, theme::border_subtle()))
                .inner_margin(egui::Margin::symmetric(10, 5)),
        )
        .show(ctx, |ui| {
            render_top_bar(
                ui,
                state,
                modern,
                audio,
                library,
                avail_w,
                eff,
                fw_ok && bank_ok,
            );
        });

    // 1b. Optional Setup Needed Banner (when wizard was dismissed before loading both)
    let show_banner =
        !(modern.setup_wizard_open || modern.setup_banner_dismissed || (fw_ok && bank_ok));
    if show_banner {
        let banner_fill = if modern.light_mode {
            Color32::from_rgb(254, 243, 199)
        } else {
            Color32::from_rgb(38, 28, 16)
        };
        egui::TopBottomPanel::top("ndm1_setup_banner")
            .frame(
                egui::Frame::NONE
                    .fill(banner_fill)
                    .stroke(Stroke::new(1.0_f32, Color32::from_rgb(165, 108, 22)))
                    .inner_margin(egui::Margin::symmetric(12, 5)),
            )
            .show(ctx, |ui| {
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), 24.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        // Rounded amber-bordered "Setup Needed" capsule pill, optically centered
                        let (pill_rect, _) =
                            ui.allocate_exact_size(Vec2::new(86.0, 20.0), egui::Sense::hover());
                        let p = ui.painter();
                        p.rect(
                            pill_rect,
                            CornerRadius::same(10),
                            theme::dim_accent(ACCENT_ORGAN, 34),
                            Stroke::new(1.0_f32, ACCENT_ORGAN),
                            egui::StrokeKind::Inside,
                        );
                        p.text(
                            pill_rect.center(),
                            egui::Align2::CENTER_CENTER,
                            "Setup Needed",
                            egui::FontId::proportional(10.0),
                            ACCENT_ORGAN,
                        );
                        ui.label(
                            egui::RichText::new("Organ & Analog Synth")
                                .size(11.0)
                                .strong()
                                .color(theme::text_primary()),
                        );
                        let msg = if !fw_ok {
                            "are ready now. Load your Firmware updater & .ns4b Sound Bank to unlock full DSP & Piano samples."
                        } else {
                            "are ready now. Load a .ns4b Sound Bank to unlock Piano samples & Factory Programs."
                        };
                        ui.label(
                            egui::RichText::new(msg)
                                .size(11.0)
                                .color(theme::text_secondary()),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            if close_icon_button(ui)
                                .on_hover_text("Dismiss setup reminder")
                                .clicked()
                            {
                                modern.setup_banner_dismissed = true;
                            }
                            if ui
                                .add_sized(
                                    [118.0, 22.0],
                                    egui::Button::new(
                                        egui::RichText::new("Open Quick Setup")
                                            .size(10.5)
                                            .strong()
                                            .color(Color32::from_rgb(9, 11, 16)),
                                    )
                                    .fill(ACCENT_PIANO)
                                    .stroke(Stroke::NONE)
                                    .corner_radius(CornerRadius::same(6)),
                                )
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .clicked()
                            {
                                modern.setup_wizard_open = true;
                            }
                        });
                    },
                );
            });
    }

    // 2. Morph, Scene, Live, Split & Transpose Ribbon
    let ribbon_fill = if modern.light_mode {
        Color32::from_rgb(241, 245, 249)
    } else {
        Color32::from_rgb(17, 21, 32)
    };
    egui::TopBottomPanel::top("ndm1_morph_ribbon")
        .frame(
            egui::Frame::NONE
                .fill(ribbon_fill)
                .stroke(Stroke::new(1.0_f32, theme::border_subtle()))
                .inner_margin(egui::Margin::symmetric(10, 4)),
        )
        .show(ctx, |ui| {
            render_morph_ribbon(ui, state, modern, audio);
        });

    // 4. Collapsible Performance Footer (Wheels / XY Pad + 4-Zone Keybed)
    let footer_fill = if modern.light_mode {
        Color32::from_rgb(241, 245, 249)
    } else {
        Color32::from_rgb(15, 19, 28)
    };
    egui::TopBottomPanel::bottom("ndm1_perf_footer")
        .frame(
            egui::Frame::NONE
                .fill(footer_fill)
                .stroke(Stroke::new(1.0_f32, theme::border_subtle()))
                .inner_margin(egui::Margin::symmetric(10, 5)),
        )
        .show(ctx, |ui| {
            footer::render_footer(ui, state, modern, audio);
        });

    // 3. Responsive 4-Bay Studio Console
    egui::CentralPanel::default()
        .frame(
            egui::Frame::NONE
                .fill(theme::bg_chassis())
                .inner_margin(egui::Margin::same(0)),
        )
        .show(ctx, |ui| {
            if eff == EffectiveLayout::Compact {
                egui::Frame::NONE
                    .inner_margin(egui::Margin {
                        left: 10,
                        right: 10,
                        top: 8,
                        bottom: 2,
                    })
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for (lbl, tab, col) in [
                                ("Organ", SectionTab::Organ, ACCENT_ORGAN),
                                ("Piano", SectionTab::Piano, ACCENT_PIANO),
                                ("Synth", SectionTab::Synth, ACCENT_SYNTH),
                                ("Effects", SectionTab::Effects, ACCENT_FX),
                            ] {
                                if chip_button(ui, lbl, modern.active_section_tab == tab, col)
                                    .clicked()
                                {
                                    modern.active_section_tab = tab;
                                }
                            }
                        });
                    });
            }

            let avail_h = ui.available_height();
            let row_h = match eff {
                EffectiveLayout::Stacked => ((avail_h - 30.0) * 0.5 - 14.0).max(274.0),
                EffectiveLayout::Inline => (avail_h - 34.0).max(320.0),
                EffectiveLayout::Compact => (avail_h - 56.0).max(300.0),
            };
            ctx.data_mut(|d| d.insert_temp(egui::Id::new("ndm1_bay_row_height"), row_h));

            egui::ScrollArea::vertical()
                .auto_shrink([false, false])
                .show(ui, |ui| {
                    egui::Frame::NONE
                        .inner_margin(egui::Margin::symmetric(10, 8))
                        .show(ui, |ui| match eff {
                            EffectiveLayout::Inline => {
                                egui::ScrollArea::horizontal()
                                    .id_salt("ndm1_inline_hscroll")
                                    .auto_shrink([false, false])
                                    .show(ui, |ui| {
                                        ui.set_min_width(ui.available_width().max(2120.0));
                                        ui.columns(4, |cols| {
                                            bays::render_organ_bay(
                                                &mut cols[0],
                                                state,
                                                modern,
                                                audio,
                                            );
                                            bays::render_piano_bay(
                                                &mut cols[1],
                                                state,
                                                modern,
                                                audio,
                                                library,
                                            );
                                            bays::render_synth_bay(
                                                &mut cols[2],
                                                state,
                                                modern,
                                                audio,
                                            );
                                            bays::render_effects_bay(
                                                &mut cols[3],
                                                state,
                                                modern,
                                                audio,
                                            );
                                        });
                                    });
                            }
                            EffectiveLayout::Stacked => {
                                ui.spacing_mut().item_spacing.x = 10.0;
                                ui.columns(2, |cols| {
                                    bays::render_organ_bay(&mut cols[0], state, modern, audio);
                                    bays::render_piano_bay(
                                        &mut cols[1],
                                        state,
                                        modern,
                                        audio,
                                        library,
                                    );
                                });
                                ui.add_space(10.0);
                                ui.columns(2, |cols| {
                                    bays::render_synth_bay(&mut cols[0], state, modern, audio);
                                    bays::render_effects_bay(&mut cols[1], state, modern, audio);
                                });
                            }
                            EffectiveLayout::Compact => match modern.active_section_tab {
                                SectionTab::Organ => {
                                    bays::render_organ_bay(ui, state, modern, audio)
                                }
                                SectionTab::Piano => {
                                    bays::render_piano_bay(ui, state, modern, audio, library)
                                }
                                SectionTab::Synth => {
                                    bays::render_synth_bay(ui, state, modern, audio)
                                }
                                SectionTab::Effects => {
                                    bays::render_effects_bay(ui, state, modern, audio)
                                }
                            },
                        });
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
        // Without input no later frame comes by itself to take the toast down (D462).
        if let Some(left) = modern.toast_remaining(now) {
            ctx.request_repaint_after(std::time::Duration::from_secs_f64(left));
        }
        egui::Area::new(egui::Id::new("ndm1_toast"))
            .anchor(egui::Align2::RIGHT_BOTTOM, Vec2::new(-16.0, -16.0))
            .order(egui::Order::Tooltip)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(theme::bg_surface())
                    .stroke(Stroke::new(1.0_f32, ACCENT_FX))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(egui::Margin::symmetric(12, 6))
                    .show(ui, |ui| {
                        ui.label(
                            egui::RichText::new(msg)
                                .size(10.5)
                                .strong()
                                .color(theme::text_primary()),
                        );
                    });
            });
    }
}

#[allow(clippy::too_many_arguments)]
fn render_top_bar(
    ui: &mut Ui,
    state: &mut Stage4PanelState,
    modern: &mut ModernUiState,
    audio: &AudioHandle,
    library: &mut BackupLibraryState,
    _avail_w: f32,
    _eff: EffectiveLayout,
    all_ready: bool,
) {
    let now = ui.ctx().input(|i| i.time);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = Vec2::new(5.0, 6.0);
        // Brand: Black M1 + ND MATRIX 1 (optically centered to 26px bar height)
        m1_badge(ui, 26.0);
        let (brand_rect, _) = ui.allocate_exact_size(Vec2::new(84.0, 26.0), egui::Sense::hover());
        {
            let p = ui.painter();
            let cy = brand_rect.center().y;
            p.text(
                egui::Pos2::new(brand_rect.left() + 1.0, cy - 5.2),
                egui::Align2::LEFT_CENTER,
                "ND MATRIX 1",
                egui::FontId::proportional(11.5),
                theme::text_primary(),
            );
            p.text(
                egui::Pos2::new(brand_rect.left() + 1.0, cy + 6.2),
                egui::Align2::LEFT_CENTER,
                "STUDIO ENGINE",
                egui::FontId::proportional(8.2),
                TEXT_MUTED,
            );
        }
        ui.separator();

        // Prev preset stepper + Preset Pill + Star + Next preset stepper + New + Save + Undo icon
        if step_arrow_button(ui, false)
            .on_hover_text("Previous Program")
            .clicked()
        {
            step_program(-1, state, modern, audio, library, now);
        }
        let dirty_prefix = if modern.dirty { "* " } else { "" };
        let (pill_rect, pill_resp) =
            ui.allocate_exact_size(Vec2::new(204.0, 24.0), egui::Sense::click());
        let pill_resp = pill_resp
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .on_hover_text("Open In-Window Preset Browser (Ctrl+K)");
        {
            let p = ui.painter();
            let border = if pill_resp.hovered() {
                ACCENT_PIANO
            } else {
                theme::border_strong()
            };
            p.rect(
                pill_rect,
                CornerRadius::same(5),
                theme::bg_inset(),
                Stroke::new(1.0_f32, border),
                egui::StrokeKind::Inside,
            );
            let id_rect = egui::Rect::from_min_size(
                pill_rect.min + Vec2::new(4.0, 3.0),
                Vec2::new(36.0, 18.0),
            );
            p.rect_filled(
                id_rect,
                CornerRadius::same(3),
                theme::dim_accent(ACCENT_PIANO, 32),
            );
            p.text(
                id_rect.center(),
                egui::Align2::CENTER_CENTER,
                &state.prog_id,
                egui::FontId::monospace(10.0),
                if modern.light_mode {
                    Color32::from_rgb(2, 132, 199)
                } else {
                    ACCENT_PIANO
                },
            );
            p.text(
                egui::Pos2::new(id_rect.right() + 7.0, pill_rect.center().y),
                egui::Align2::LEFT_CENTER,
                format!("{dirty_prefix}{}", state.prog_title),
                egui::FontId::proportional(11.0),
                theme::text_primary(),
            );
            // Subtle "Split / Layer" tag pill on right inside preset pill (matches HTML)
            let tag_rect = egui::Rect::from_min_size(
                egui::Pos2::new(pill_rect.right() - 80.0, pill_rect.top() + 4.0),
                Vec2::new(60.0, 16.0),
            );
            p.rect_filled(tag_rect, CornerRadius::same(8), theme::bg_surface_2());
            p.text(
                tag_rect.center(),
                egui::Align2::CENTER_CENTER,
                if state.split_active {
                    "Split / Layer"
                } else {
                    "Layer"
                },
                egui::FontId::proportional(8.5),
                TEXT_MUTED,
            );
            let cx = pill_rect.right() - 10.0;
            let cy = pill_rect.center().y;
            p.add(egui::Shape::line(
                vec![
                    egui::Pos2::new(cx - 3.0, cy - 1.3),
                    egui::Pos2::new(cx, cy + 1.7),
                    egui::Pos2::new(cx + 3.0, cy - 1.3),
                ],
                Stroke::new(1.3_f32, TEXT_MUTED),
            ));
        }
        if pill_resp.clicked() {
            modern.browser_open = !modern.browser_open;
        }
        let is_fav = modern.is_favorite(&state.prog_id);
        if star_button(ui, is_fav)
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
        if step_arrow_button(ui, true)
            .on_hover_text("Next Program")
            .clicked()
        {
            step_program(1, state, modern, audio, library, now);
        }
        if ui
            .add(
                egui::Button::new(egui::RichText::new("+ New").size(10.5))
                    .min_size(Vec2::new(48.0, 24.0)),
            )
            .clicked()
        {
            state.prog_id = "NEW".to_string();
            state.prog_title = "Init Program".to_string();
            modern.browser_selected = None;
            modern.dirty = true;
            modern.show_toast("Initialized blank preset", now);
        }
        if ui
            .add(
                egui::Button::new(egui::RichText::new("Save").size(10.5))
                    .min_size(Vec2::new(42.0, 24.0)),
            )
            .clicked()
        {
            modern.open_save_modal_for_current(&state.prog_id, &state.prog_title);
        }
        if undo_icon_button(ui)
            .on_hover_text("Undo last program edit")
            .clicked()
        {
            // The plugin has no engine Undo (`app_shortcuts` is off only there), so the screen
            // must not go back while the sound stays.
            if modern.app_shortcuts {
                state.restore_sample_name(audio.edit_count());
                modern.undo_preset_views(state, audio.edit_count());
            }
            audio.send_command(AudioCommand::Program(ProgramEdit::Undo));
            modern.show_toast("Undo", now);
        }

        // Grouped Master Clock Pill (uniform 24px height, centered items — matches HTML)
        egui::Frame::NONE
            .fill(theme::bg_inset())
            .stroke(Stroke::new(1.0_f32, theme::border_subtle()))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(egui::Margin::symmetric(6, 2))
            .show(ui, |ui| {
                ui.set_height(20.0);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 4.0;
                    ui.label(
                        egui::RichText::new("CLK")
                            .size(9.0)
                            .strong()
                            .color(TEXT_MUTED),
                    );
                    if ui
                        .add(
                            egui::DragValue::new(&mut modern.bpm)
                                .range(30.0..=300.0)
                                .speed(0.5)
                                .fixed_decimals(1),
                        )
                        .on_hover_text("Master Clock BPM (drag to adjust)")
                        .changed()
                    {
                        audio.send_command(AudioCommand::Program(ProgramEdit::MasterBpm(
                            modern.bpm,
                        )));
                    }
                    for (lbl, active, tip, kind) in [
                        (
                            "TAP",
                            false,
                            "Tap Tempo: tap at least four times (manual p.40)",
                            0u8,
                        ),
                        ("PED", modern.pedal_tap, "Use Pedal for Tap Tempo", 2u8),
                    ] {
                        let fill = if active {
                            theme::dim_accent(ACCENT_PIANO, 44)
                        } else {
                            theme::bg_surface_2()
                        };
                        let stroke = if active {
                            ACCENT_PIANO
                        } else {
                            theme::border_subtle()
                        };
                        let txt = if active {
                            theme::text_primary()
                        } else {
                            theme::text_secondary()
                        };
                        if ui
                            .add_sized(
                                [0.0, 18.0],
                                egui::Button::new(
                                    egui::RichText::new(lbl).size(9.5).strong().color(txt),
                                )
                                .fill(fill)
                                .stroke(Stroke::new(1.0_f32, stroke))
                                .corner_radius(CornerRadius::same(4)),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(tip)
                            .clicked()
                        {
                            match kind {
                                0 => tap_tempo(state, modern, audio, now),
                                _ => {
                                    modern.pedal_tap = !modern.pedal_tap;
                                    audio.send_command(AudioCommand::Program(
                                        ProgramEdit::PedalTap(modern.pedal_tap),
                                    ));
                                }
                            }
                        }
                    }
                });
            });

        // Segmented Responsive Layout Switcher [ Auto | Inline | 2x2 | Tabs ] (exact 24px height)
        egui::Frame::NONE
            .fill(theme::bg_inset())
            .stroke(Stroke::new(1.0_f32, theme::border_subtle()))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(egui::Margin::same(2))
            .show(ui, |ui| {
                ui.set_height(20.0);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 2.0;
                    for (lbl, mode, tip) in [
                        (
                            "Auto",
                            LayoutMode::Auto,
                            "Automatic responsive layout (2x2 / Inline / Tabs)",
                        ),
                        (
                            "Inline",
                            LayoutMode::Inline,
                            "All 4 engine bays side-by-side (horizontal scroll if narrow)",
                        ),
                        (
                            "2×2",
                            LayoutMode::Stacked,
                            "2×2 studio console grid (Organ/Piano + Synth/Effects)",
                        ),
                        (
                            "Tabs",
                            LayoutMode::Compact,
                            "Single focused bay with section tabs",
                        ),
                    ] {
                        let active = modern.layout == mode;
                        let fill = if active {
                            theme::bg_surface_3()
                        } else {
                            Color32::TRANSPARENT
                        };
                        let txt = if active {
                            theme::text_primary()
                        } else {
                            TEXT_MUTED
                        };
                        if ui
                            .add_sized(
                                [0.0, 18.0],
                                egui::Button::new(
                                    egui::RichText::new(lbl).size(9.5).strong().color(txt),
                                )
                                .fill(fill)
                                .stroke(Stroke::NONE)
                                .corner_radius(CornerRadius::same(4)),
                            )
                            .on_hover_cursor(egui::CursorIcon::PointingHand)
                            .on_hover_text(tip)
                            .clicked()
                        {
                            modern.layout = mode;
                        }
                    }
                });
            });
        // Grouped Font / UI Scale capsule [ A-  100%  A+ ] (uniform 24px height)
        egui::Frame::NONE
            .fill(theme::bg_inset())
            .stroke(Stroke::new(1.0_f32, theme::border_subtle()))
            .corner_radius(CornerRadius::same(6))
            .inner_margin(egui::Margin::symmetric(4, 2))
            .show(ui, |ui| {
                ui.set_height(20.0);
                ui.with_layout(egui::Layout::left_to_right(egui::Align::Center), |ui| {
                    ui.spacing_mut().item_spacing.x = 3.0;
                    if ui
                        .add_sized(
                            [22.0, 18.0],
                            egui::Button::new(
                                egui::RichText::new("A-")
                                    .size(9.5)
                                    .strong()
                                    .color(theme::text_secondary()),
                            )
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(4)),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text("Decrease UI & font size")
                        .clicked()
                    {
                        modern.ui_scale = (modern.ui_scale - shortcuts::SCALE_STEP)
                            .clamp(shortcuts::SCALE_RANGE.0, shortcuts::SCALE_RANGE.1);
                    }
                    ui.label(
                        egui::RichText::new(format!(
                            "{}%",
                            (modern.ui_scale * 100.0).round() as u32
                        ))
                        .size(9.5)
                        .monospace()
                        .color(theme::text_primary()),
                    );
                    if ui
                        .add_sized(
                            [22.0, 18.0],
                            egui::Button::new(
                                egui::RichText::new("A+")
                                    .size(9.5)
                                    .strong()
                                    .color(theme::text_secondary()),
                            )
                            .fill(Color32::TRANSPARENT)
                            .stroke(Stroke::NONE)
                            .corner_radius(CornerRadius::same(4)),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text("Increase UI & font size")
                        .clicked()
                    {
                        modern.ui_scale = (modern.ui_scale + shortcuts::SCALE_STEP)
                            .clamp(shortcuts::SCALE_RANGE.0, shortcuts::SCALE_RANGE.1);
                    }
                });
            });
        // Right-aligned Master Level, Stereo Meter, Setup, Theme Toggle, Settings Gear, Panic
        // Only right-align when there is comfortable room (> 256px remaining); otherwise wrap cleanly with zero overlap.
        let right_block = |ui: &mut Ui| {
            if ui
                .add(
                    egui::Button::new(egui::RichText::new("!").strong().color(ACCENT_WARN))
                        .min_size(Vec2::new(24.0, 24.0)),
                )
                .on_hover_text("All Notes Off (MIDI Panic)")
                .clicked()
            {
                audio.send_keyboard_midi(MidiEvent::ControlChange {
                    channel: 0,
                    controller: nord_core::midi::cc::ALL_NOTES_OFF,
                    value: 0,
                });
                modern.show_toast("All Notes Off (Panic)", now);
            }
            if gear_button(ui, modern.settings_open)
                .on_hover_text("Settings & Engine Menus")
                .clicked()
            {
                modern.settings_open = !modern.settings_open;
            }
            // Sun / Moon Dark <-> Light Theme Icon Toggle (24x24, right next to Settings gear)
            if widgets::theme_toggle_button(ui, modern.light_mode).clicked() {
                modern.light_mode = !modern.light_mode;
                theme::apply_modern_visuals_mode(ui.ctx(), modern.light_mode);
            }
            let (setup_lbl, setup_col) = if all_ready {
                ("Ready", ACCENT_FX)
            } else {
                ("Setup", ACCENT_ORGAN)
            };
            if ui
                .add_sized(
                    [56.0, 24.0],
                    egui::Button::new(
                        egui::RichText::new(setup_lbl)
                            .size(10.5)
                            .strong()
                            .color(setup_col),
                    )
                    .fill(theme::bg_surface_2())
                    .stroke(Stroke::new(1.0_f32, setup_col))
                    .corner_radius(CornerRadius::same(6)),
                )
                .on_hover_text("Open Guided Quick Setup (Firmware, Sound Bank & Audio)")
                .clicked()
            {
                modern.setup_wizard_open = true;
            }
            let (m_rect, _) = ui.allocate_exact_size(Vec2::new(50.0, 15.0), egui::Sense::hover());
            {
                // Live ballistic peak meter driven by instantaneous per-block audio peak
                let raw_peak = audio.meter().live_peak().clamp(0.0, 1.0);
                // The level of the sound itself: a held note that has decayed shows a low level
                // (issue #968), no stand-in value while keys are down.
                let target = if raw_peak > 0.002 {
                    raw_peak.powf(0.55).clamp(0.0, 1.0)
                } else {
                    0.0
                };
                let sm_id = egui::Id::new("ndm1_live_meter_level");
                let prev: f32 = ui.ctx().data(|d| d.get_temp(sm_id).unwrap_or(0.0));
                let cur = if target > prev {
                    prev + (target - prev) * 0.55
                } else {
                    let decayed = prev * 0.88;
                    if decayed < 0.004 && target <= 0.002 {
                        0.0
                    } else {
                        decayed.max(target)
                    }
                };
                ui.ctx().data_mut(|d| d.insert_temp(sm_id, cur));
                if cur > 0.004 || target > 0.004 {
                    ui.ctx().request_repaint();
                }

                let meter_color = |t: f32| -> Color32 {
                    let t = t.clamp(0.0, 1.0);
                    let lerp = |a: (f32, f32, f32), b: (f32, f32, f32), u: f32| -> Color32 {
                        Color32::from_rgb(
                            (a.0 + (b.0 - a.0) * u).round() as u8,
                            (a.1 + (b.1 - a.1) * u).round() as u8,
                            (a.2 + (b.2 - a.2) * u).round() as u8,
                        )
                    };
                    let green = (16.0, 185.0, 129.0);
                    let amber = (245.0, 158.0, 11.0);
                    let coral = (251.0, 113.0, 133.0);
                    if t < 0.65 {
                        lerp(green, (110.0, 210.0, 110.0), t / 0.65)
                    } else if t < 0.85 {
                        lerp((110.0, 210.0, 110.0), amber, (t - 0.65) / 0.20)
                    } else {
                        lerp(amber, coral, (t - 0.85) / 0.15)
                    }
                };

                let p = ui.painter();
                let lvls = [cur, (cur * 0.93).clamp(0.0, 1.0)];
                for (row, lvl) in [(1.0_f32, lvls[0]), (8.5_f32, lvls[1])] {
                    let bar = egui::Rect::from_min_size(
                        m_rect.min + Vec2::new(0.0, row),
                        Vec2::new(m_rect.width(), 5.5),
                    );
                    p.rect(
                        bar,
                        CornerRadius::same(3),
                        theme::bg_inset(),
                        Stroke::new(1.0_f32, theme::border_subtle()),
                        egui::StrokeKind::Inside,
                    );
                    let inner = bar.shrink(1.0);
                    let fill_w = inner.width() * lvl;
                    if fill_w >= 1.5 {
                        // Single unified GPU vertex-colored capsule mesh (smooth gradient, zero banding, rounded ends)
                        let r = (inner.height() * 0.5).min(fill_w * 0.5);
                        let x_left = inner.left();
                        let x_right = inner.left() + fill_w;
                        let cy = inner.center().y;
                        let mut cols: Vec<(f32, f32)> = Vec::with_capacity(14);
                        const CAP_STEPS: usize = 4;
                        for k in 0..=CAP_STEPS {
                            let a = std::f32::consts::PI * 0.5 * (k as f32 / CAP_STEPS as f32);
                            let x = x_left + r * (1.0 - a.cos());
                            let half_h = r * a.sin();
                            cols.push((x, half_h));
                        }
                        // Mid gradient stop pins at 65% and 85% of full track width so colors interpolate smoothly
                        for stop in [0.65_f32, 0.85_f32] {
                            let sx = inner.left() + inner.width() * stop;
                            if sx > x_left + r + 0.2 && sx < x_right - r - 0.2 {
                                cols.push((sx, r));
                            }
                        }
                        for k in 0..=CAP_STEPS {
                            let a =
                                std::f32::consts::PI * 0.5 * (1.0 - (k as f32 / CAP_STEPS as f32));
                            let x = x_right - r * (1.0 - a.cos());
                            let half_h = r * a.sin();
                            cols.push((x, half_h));
                        }
                        let mut mesh = egui::Mesh::default();
                        for &(x, half_h) in &cols {
                            let t = ((x - inner.left()) / inner.width().max(1e-4)).clamp(0.0, 1.0);
                            let col = meter_color(t);
                            mesh.colored_vertex(egui::Pos2::new(x, cy - half_h), col);
                            mesh.colored_vertex(egui::Pos2::new(x, cy + half_h), col);
                        }
                        for i in 0..(cols.len() - 1) {
                            let base = (i * 2) as u32;
                            mesh.add_triangle(base, base + 2, base + 3);
                            mesh.add_triangle(base, base + 3, base + 1);
                        }
                        p.add(egui::Shape::mesh(mesh));
                    }
                }
            }
            if arc_knob(
                ui,
                "",
                &mut state.master_volume,
                0.0,
                1.0,
                0.85,
                "%",
                theme::text_primary(),
                22.0,
                false,
            ) {
                audio.send_command(AudioCommand::SetMasterVolume(state.master_volume));
            }
        };
        let rem_w = ui.max_rect().right() - ui.cursor().left();
        if rem_w >= 260.0 {
            ui.with_layout(
                egui::Layout::right_to_left(egui::Align::Center),
                right_block,
            );
        } else {
            ui.end_row();
            ui.with_layout(
                egui::Layout::right_to_left(egui::Align::Center),
                right_block,
            );
        }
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
        for (idx, lbl, lvl) in [
            (0u8, "Mod Wheel", state.mod_wheel),
            (1u8, "Aftertouch", modern.aftertouch),
            (2u8, "Ctrl Pedal", 0.45_f32),
        ] {
            let active = modern.morph_assign_source == Some(idx);
            if morph_capsule_pill(ui, lbl, active || lvl > 0.05, active, lvl)
                .on_hover_text(format!(
                    "Morph Assign: {lbl} (click to highlight morph targets)"
                ))
                .clicked()
            {
                modern.morph_assign_source = if active { None } else { Some(idx) };
                state.morph_wheel_active = modern.morph_assign_source == Some(0);
                state.morph_at_active = modern.morph_assign_source == Some(1);
                state.morph_ctrl_active = modern.morph_assign_source == Some(2);
            }
        }
        if chip_button(ui, "CLEAR", false, ACCENT_WARN)
            .on_hover_text("Clear morph assignments")
            .clicked()
        {
            if let Some(src_idx) = modern.morph_assign_source {
                let src = match src_idx {
                    0 => MorphSource::ModWheel,
                    1 => MorphSource::Aftertouch,
                    _ => MorphSource::ControlPedal,
                };
                audio.send_command(AudioCommand::Program(ProgramEdit::ClearMorph(src)));
            }
            modern.morph_assign_source = None;
            state.morph_wheel_active = false;
            state.morph_at_active = false;
            state.morph_ctrl_active = false;
        }

        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            // Grouped Transpose pill [ -  0 st  + ] (matches HTML)
            egui::Frame::NONE
                .fill(theme::bg_inset())
                .stroke(Stroke::new(1.0_f32, theme::border_subtle()))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::symmetric(4, 2))
                .show(ui, |ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(72.0, 18.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            let (m_rect, m_resp) =
                                ui.allocate_exact_size(Vec2::new(16.0, 18.0), egui::Sense::click());
                            ui.painter().text(
                                m_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                "-",
                                egui::FontId::proportional(11.0),
                                if m_resp.hovered() {
                                    theme::text_primary()
                                } else {
                                    theme::text_secondary()
                                },
                            );
                            if m_resp
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text("Transpose down 1 semitone")
                                .clicked()
                            {
                                modern.transpose = (modern.transpose - 1).clamp(-6, 6);
                                audio.send_command(AudioCommand::Program(ProgramEdit::Transpose(
                                    modern.transpose,
                                )));
                            }
                            let (lbl_rect, _) =
                                ui.allocate_exact_size(Vec2::new(36.0, 18.0), egui::Sense::hover());
                            ui.painter().text(
                                lbl_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                format!("{:+} st", modern.transpose),
                                egui::FontId::monospace(10.0),
                                theme::text_primary(),
                            );
                            let (p_rect, p_resp) =
                                ui.allocate_exact_size(Vec2::new(16.0, 18.0), egui::Sense::click());
                            ui.painter().text(
                                p_rect.center(),
                                egui::Align2::CENTER_CENTER,
                                "+",
                                egui::FontId::proportional(11.0),
                                if p_resp.hovered() {
                                    theme::text_primary()
                                } else {
                                    theme::text_secondary()
                                },
                            );
                            if p_resp
                                .on_hover_cursor(egui::CursorIcon::PointingHand)
                                .on_hover_text("Transpose up 1 semitone")
                                .clicked()
                            {
                                modern.transpose = (modern.transpose + 1).clamp(-6, 6);
                                audio.send_command(AudioCommand::Program(ProgramEdit::Transpose(
                                    modern.transpose,
                                )));
                            }
                        },
                    );
                });
            ui.label(
                egui::RichText::new("TRANSP")
                    .size(9.0)
                    .strong()
                    .color(TEXT_MUTED),
            );

            // Split
            // Toggles SPLIT ON only: the split points of the program (notes, flags, crossfades) are
            // the panel's `program_ui.split` and go out unchanged.
            let label = state.program_ui.split.chip_label();
            if chip_button(ui, &label, state.split_active, ACCENT_PIANO)
                .on_hover_text("Toggle the keyboard split (points are set on the Split screen)")
                .clicked()
            {
                let cfg = state.program_ui.split.toggle_on();
                state.split_active = cfg.on;
                audio.send_command(AudioCommand::Program(ProgramEdit::Split(cfg)));
            }
            ui.label(
                egui::RichText::new("SPLIT")
                    .size(9.0)
                    .strong()
                    .color(TEXT_MUTED),
            );

            // Segmented Scene [ I | II ] capsule matching HTML (left-to-right order)
            egui::Frame::NONE
                .fill(theme::bg_inset())
                .stroke(Stroke::new(1.0_f32, theme::border_subtle()))
                .corner_radius(CornerRadius::same(6))
                .inner_margin(egui::Margin::same(2))
                .show(ui, |ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(42.0, 18.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            for (lbl, is_ii) in [("I", false), ("II", true)] {
                                let active = modern.scene_ii == is_ii;
                                let fill = if active {
                                    theme::bg_surface_3()
                                } else {
                                    Color32::TRANSPARENT
                                };
                                let txt = if active {
                                    theme::text_primary()
                                } else {
                                    TEXT_MUTED
                                };
                                if ui
                                    .add_sized(
                                        [20.0, 18.0],
                                        egui::Button::new(
                                            egui::RichText::new(lbl).size(10.0).strong().color(txt),
                                        )
                                        .fill(fill)
                                        .stroke(Stroke::NONE)
                                        .corner_radius(CornerRadius::same(4)),
                                    )
                                    .on_hover_text(format!("Layer Scene {lbl}"))
                                    .clicked()
                                {
                                    modern.scene_ii = is_ii;
                                    audio.send_command(AudioCommand::Program(
                                        ProgramEdit::LayerScene2(is_ii),
                                    ));
                                }
                            }
                        },
                    );
                });
            ui.label(
                egui::RichText::new("SCENE")
                    .size(9.0)
                    .strong()
                    .color(TEXT_MUTED),
            );

            // Live Mode (manual p.13, p.44) is driven by the Program bay of the classic panel
            // (slots live in the user library); the Modern UI has no path to it yet (OQ66).
            ui.add_enabled_ui(false, |ui| {
                chip_button(ui, "LIVE", false, ACCENT_ORGAN).on_disabled_hover_text(
                    "Live Mode is not available in the Modern UI yet (OQ66)",
                );
            });
        });
    });
}

/// TAP on the Master Clock pill: the Program bay's tap tempo (`ClockUi::tap`, manual p.40: at
/// least four taps), sent as `ProgramEdit::MasterBpm`.
fn tap_tempo(
    state: &mut Stage4PanelState,
    modern: &mut ModernUiState,
    audio: &AudioHandle,
    now: f64,
) {
    let now_ms = (now * 1000.0) as u32;
    match state.program_ui.clock.tap(now_ms) {
        Some(bpm) => {
            modern.bpm = bpm;
            audio.send_command(AudioCommand::Program(ProgramEdit::MasterBpm(bpm)));
            modern.show_toast(format!("Clock {bpm:.1} BPM"), now);
        }
        None => modern.show_toast("Tap tempo: keep tapping (4 taps)", now),
    }
}

fn next_program_index(current: Option<usize>, len: usize, delta: isize) -> Option<usize> {
    if len == 0 {
        return None;
    }
    let idx = match current {
        Some(cur) => (cur as isize + delta).rem_euclid(len as isize) as usize,
        None if delta >= 0 => 0,
        None => len - 1,
    };
    Some(idx)
}

fn step_program(
    delta: isize,
    state: &mut Stage4PanelState,
    modern: &mut ModernUiState,
    audio: &AudioHandle,
    library: &mut BackupLibraryState,
    now: f64,
) {
    let ordered = library.ordered_program_entries();

    if ordered.is_empty() {
        modern.browser_open = true;
        modern.show_toast("Load an .ns4b Sound Bank to step presets", now);
        return;
    }

    let cur_idx = modern
        .last_program_entry
        .as_deref()
        .and_then(|last| ordered.iter().position(|e| e == last))
        .or_else(|| {
            ordered.iter().position(|e| {
                library
                    .program_slot_label(e)
                    .is_some_and(|(hw, _)| hw.eq_ignore_ascii_case(&state.prog_id))
            })
        });

    if let Some(next_idx) = next_program_index(cur_idx, ordered.len(), delta) {
        let entry = ordered[next_idx].clone();
        library.load_program_entry(&entry, state, audio);
        if let Some((hw, _)) = library.program_slot_label(&entry) {
            state.prog_id = hw;
        }
        modern.last_program_entry = Some(entry.clone());
        modern.browser_selected = Some(entry);
        modern.dirty = false;
        modern.show_toast(
            format!("Loaded {} · {}", state.prog_id, state.prog_title),
            now,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn program_stepper_wraps_forward_and_backward() {
        assert_eq!(next_program_index(None, 0, 1), None);
        assert_eq!(next_program_index(None, 5, 1), Some(0));
        assert_eq!(next_program_index(None, 5, -1), Some(4));
        assert_eq!(next_program_index(Some(0), 5, -1), Some(4));
        assert_eq!(next_program_index(Some(4), 5, 1), Some(0));
        assert_eq!(next_program_index(Some(2), 5, 1), Some(3));
    }

    #[test]
    fn tap_tempo_sets_the_master_clock_after_four_taps() {
        let (audio, rx) = AudioHandle::new();
        let mut state = Stage4PanelState::default();
        let mut modern = ModernUiState::new(true);
        for i in 0..3 {
            tap_tempo(&mut state, &mut modern, &audio, 10.0 + f64::from(i) * 0.5);
        }
        assert!(rx.try_recv().is_err(), "no tempo before the fourth tap");
        tap_tempo(&mut state, &mut modern, &audio, 11.5);
        assert!((modern.bpm - 120.0).abs() < 0.5, "{}", modern.bpm);
        match rx.try_recv() {
            Ok(AudioCommand::Program(ProgramEdit::MasterBpm(bpm))) => {
                assert!((bpm - 120.0).abs() < 0.5)
            }
            _ => panic!("expected MasterBpm"),
        }
    }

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
