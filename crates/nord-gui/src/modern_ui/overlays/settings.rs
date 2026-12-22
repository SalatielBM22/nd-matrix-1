//! In-window 10-Section Settings Sidebar (Audio Output #739, MIDI, Firmware/Library, 8 Menus).

use super::setup::paste_into_input;
use super::{apply_firmware_path, apply_primary_bank_path, paint_backdrop};
use crate::audio::{
    audio_devices, midi_ports, AudioCommand, AudioHandle, ProgramEdit, SettingsEdit,
};
use crate::library::BackupLibraryState;
use crate::modern_ui::state::{ModernUiState, PickTarget, SettingsTab};
use crate::modern_ui::theme::{
    self, dim_accent, ACCENT_FX, ACCENT_ORGAN, ACCENT_PIANO, TEXT_MUTED,
};
use crate::modern_ui::widgets::{close_icon_button, modern_select};
use crate::os_update_panel::OsUpdatePanel;
use egui::{Align2, Color32, CornerRadius, FontId, Pos2, Rect, Sense, Stroke, Ui, Vec2};
use nord_panel::menus::{self as panel_menus, ItemKind, Menu as PanelMenu, Value as MenuValue};
use std::path::Path;

pub fn render_settings_drawer(
    ctx: &egui::Context,
    modern: &mut ModernUiState,
    audio: &AudioHandle,
    library: &mut BackupLibraryState,
    os_update: &mut OsUpdatePanel,
) {
    if !modern.settings_open {
        return;
    }
    if paint_backdrop(ctx, "modern_settings_bg", 175, true) {
        modern.settings_open = false;
        return;
    }
    let now = ctx.input(|i| i.time);
    let mut open = modern.settings_open;
    let screen = ctx.screen_rect().size();
    let win_w = (screen.x - 48.0).clamp(620.0, 860.0);
    let win_h = (screen.y - 64.0).clamp(400.0, 540.0);
    let fw_ok = os_update.is_loaded();
    let bank_ok = library.archive.is_some();

    egui::Window::new("ND Matrix 1 — Settings & Menus")
        .id(egui::Id::new("modern_settings_drawer"))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .fixed_size(Vec2::new(win_w, win_h))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .order(egui::Order::Foreground)
        .frame(
            egui::Frame::NONE
                .fill(theme::bg_surface())
                .stroke(Stroke::new(1.0_f32, theme::border_strong()))
                .corner_radius(CornerRadius::same(10))
                .inner_margin(egui::Margin::same(0)),
        )
        .show(ctx, |ui| {
            // 1. Header Bar
            egui::Frame::NONE
                .fill(theme::bg_header())
                .corner_radius(CornerRadius {
                    nw: 10,
                    ne: 10,
                    sw: 0,
                    se: 0,
                })
                .inner_margin(egui::Margin::symmetric(14, 10))
                .show(ui, |ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(ui.available_width(), 24.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.label(
                                egui::RichText::new("ND Matrix 1 — Settings & Engine Menus")
                                    .size(12.5)
                                    .strong()
                                    .color(theme::text_primary()),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if close_icon_button(ui).clicked() {
                                        open = false;
                                    }
                                    if ui
                                        .add_sized(
                                            [106.0, 24.0],
                                            egui::Button::new(
                                                egui::RichText::new("Guided Setup...")
                                                    .size(10.5)
                                                    .strong()
                                                    .color(if theme::is_light_mode() {
                                                        Color32::from_rgb(180, 83, 9)
                                                    } else {
                                                        Color32::from_rgb(252, 211, 77)
                                                    }),
                                            )
                                            .fill(dim_accent(ACCENT_ORGAN, 22))
                                            .stroke(Stroke::new(
                                                1.0_f32,
                                                dim_accent(ACCENT_ORGAN, 145),
                                            ))
                                            .corner_radius(CornerRadius::same(6)),
                                        )
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .clicked()
                                    {
                                        open = false;
                                        modern.setup_wizard_open = true;
                                    }
                                },
                            );
                        },
                    );
                });

            // Hairline below header
            let hdr_sep = ui
                .allocate_exact_size(Vec2::new(win_w, 1.0), Sense::hover())
                .0;
            ui.painter().rect_filled(hdr_sep, 0.0, theme::border_subtle());

            // 2. Body: Left Sidebar + Right Scrollable Content
            let body_h = (win_h - 46.0).max(200.0);
            let nav_w = 176.0_f32;
            let content_w = (win_w - nav_w - 1.0).max(320.0);

            ui.horizontal_top(|ui| {
                ui.spacing_mut().item_spacing = Vec2::ZERO;

                // Left 10-section navigation sidebar
                egui::Frame::NONE
                    .fill(theme::bg_sidebar())
                    .corner_radius(CornerRadius {
                        nw: 0,
                        ne: 0,
                        sw: 10,
                        se: 0,
                    })
                    .inner_margin(egui::Margin::symmetric(8, 10))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(nav_w - 16.0);
                            ui.set_min_height(body_h - 20.0);
                            ui.spacing_mut().item_spacing.y = 3.0;
                            for tab in SettingsTab::ALL {
                                let active = modern.settings_tab == tab;
                                let pill = if tab == SettingsTab::Library {
                                    if fw_ok && bank_ok {
                                        Some(("Ready", ACCENT_FX))
                                    } else {
                                        Some(("Setup", ACCENT_ORGAN))
                                    }
                                } else {
                                    None
                                };
                                if nav_tab_button(ui, tab.label(), active, pill) {
                                    modern.settings_tab = tab;
                                }
                            }
                        });
                    });

                // Vertical 1px divider
                let vsep = ui
                    .allocate_exact_size(Vec2::new(1.0, body_h), Sense::hover())
                    .0;
                ui.painter().rect_filled(vsep, 0.0, theme::border_subtle());

                // Right settings content pane
                egui::Frame::NONE
                    .fill(theme::bg_chassis())
                    .corner_radius(CornerRadius {
                        nw: 0,
                        ne: 0,
                        sw: 0,
                        se: 10,
                    })
                    .inner_margin(egui::Margin::symmetric(16, 14))
                    .show(ui, |ui| {
                        ui.vertical(|ui| {
                            ui.set_width(content_w - 32.0);
                            ui.set_min_height(body_h - 28.0);
                            egui::ScrollArea::vertical()
                                .id_salt("modern_settings_content_scroll")
                                .max_height(body_h - 28.0)
                                .auto_shrink([false, false])
                                .show(ui, |ui| {
                                    ui.vertical(|ui| {
                                        ui.set_width(content_w - 36.0);
                                        ui.spacing_mut().item_spacing.y = 12.0;
                                        match modern.settings_tab {
                                            SettingsTab::Library => render_library_tab(
                                                ui, modern, library, os_update, fw_ok, bank_ok, now,
                                            ),
                                            SettingsTab::Audio => {
                                                render_audio_tab(ui, modern, audio, now);
                                            }
                                            SettingsTab::Midi => {
                                                settings_card(ui, "MIDI INPUT PORT", None, |ui| {
                                                    if let Some(ports) = audio.midi_ports() {
                                                        midi_ports::show(ui, ports);
                                                    } else {
                                                        ui.label(
                                                            egui::RichText::new(
                                                                "Host MIDI active (plugin mode).",
                                                            )
                                                            .size(11.0)
                                                            .color(theme::text_secondary()),
                                                        );
                                                    }
                                                });
                                                render_panel_menu_items(
                                                    ui,
                                                    PanelMenu::Midi,
                                                    modern,
                                                    audio,
                                                );
                                            }
                                            SettingsTab::System => {
                                                if let Some(updater) = &mut modern.updater {
                                                    settings_card(ui, "APP UPDATES", None, |ui| {
                                                        updater.show_settings(ui)
                                                    });
                                                }
                                                settings_card(
                                                    ui,
                                                    "INTERFACE & DISPLAY",
                                                    None,
                                                    |ui| {
                                                        setting_row(
                                                            ui,
                                                            "UI Scale & Font Size",
                                                            |ui| {
                                                                if ui
                                                                    .add_sized(
                                                                        [48.0, 22.0],
                                                                        egui::Button::new(
                                                                            egui::RichText::new(
                                                                                "Reset",
                                                                            )
                                                                            .size(10.0)
                                                                            .color(theme::text_secondary()),
                                                                        )
                                                                        .fill(theme::bg_surface_2())
                                                                        .stroke(Stroke::new(
                                                                            1.0_f32,
                                                                            theme::border_subtle(),
                                                                        ))
                                                                        .corner_radius(
                                                                            CornerRadius::same(4),
                                                                        ),
                                                                    )
                                                                    .on_hover_cursor(
                                                                        egui::CursorIcon::PointingHand,
                                                                    )
                                                                    .clicked()
                                                                {
                                                                    modern.ui_scale = 1.0;
                                                                }
                                                                modern_scale_slider(
                                                                    ui,
                                                                    &mut modern.ui_scale,
                                                                );
                                                            },
                                                        );
                                                        row_divider(ui);
                                                        setting_row(
                                                            ui,
                                                            "Theme (Dark Obsidian / Studio Light)",
                                                            |ui| {
                                                                if ui
                                                                    .add_sized(
                                                                        [72.0, 22.0],
                                                                        egui::Button::new(
                                                                            egui::RichText::new(
                                                                                if modern.light_mode {
                                                                                    "Light"
                                                                                } else {
                                                                                    "Dark"
                                                                                },
                                                                            )
                                                                            .size(10.0)
                                                                            .strong()
                                                                            .color(ACCENT_PIANO),
                                                                        )
                                                                        .fill(dim_accent(
                                                                            ACCENT_PIANO,
                                                                            36,
                                                                        ))
                                                                        .stroke(Stroke::new(
                                                                            1.0_f32,
                                                                            ACCENT_PIANO,
                                                                        ))
                                                                        .corner_radius(
                                                                            CornerRadius::same(4),
                                                                        ),
                                                                    )
                                                                    .on_hover_cursor(
                                                                        egui::CursorIcon::PointingHand,
                                                                    )
                                                                    .clicked()
                                                                {
                                                                    modern.light_mode =
                                                                        !modern.light_mode;
                                                                    crate::modern_ui::theme::apply_modern_visuals_mode(
                                                                        ui.ctx(),
                                                                        modern.light_mode,
                                                                    );
                                                                }
                                                            },
                                                        );
                                                    },
                                                );
                                                settings_card(
                                                    ui,
                                                    "SHORTCUTS & HELP",
                                                    None,
                                                    |ui| {
                                                        for (idx, (keys, desc)) in [
                                                            ("A S D F G H J K L ; '", "Play white keys (W E T Y U O P black keys)"),
                                                            ("Z / X  ·  C / V  ·  Space", "Octave down/up · Velocity · Sustain pedal"),
                                                            ("Ctrl+K  ·  Ctrl+S  ·  Esc", "Preset Browser · Save Preset · Close overlay"),
                                                            ("Ctrl+ / Ctrl- / Ctrl+0", "Increase / decrease / reset UI scale (100%)"),
                                                            ("Drag & Drop", "Load .ns4b bank, .ns4p program, .npno/.sfz piano, .nsmp4, or OS updater"),
                                                        ]
                                                        .into_iter()
                                                        .enumerate()
                                                        {
                                                            if idx > 0 {
                                                                row_divider(ui);
                                                            }
                                                            setting_row(ui, desc, |ui| {
                                                                ui.label(
                                                                    egui::RichText::new(keys)
                                                                        .size(9.5)
                                                                        .monospace()
                                                                        .color(ACCENT_PIANO),
                                                                );
                                                            });
                                                        }
                                                    },
                                                );
                                                render_panel_menu_items(
                                                    ui,
                                                    PanelMenu::System,
                                                    modern,
                                                    audio,
                                                );
                                            }
                                            SettingsTab::Sound => {
                                                render_panel_menu_items(
                                                    ui,
                                                    PanelMenu::Sound,
                                                    modern,
                                                    audio,
                                                );
                                            }
                                            SettingsTab::Output => {
                                                render_panel_menu_items(
                                                    ui,
                                                    PanelMenu::Output,
                                                    modern,
                                                    audio,
                                                );
                                            }
                                            SettingsTab::Pedal => {
                                                render_panel_menu_items(
                                                    ui,
                                                    PanelMenu::Pedal,
                                                    modern,
                                                    audio,
                                                );
                                            }
                                            SettingsTab::AuxKb => {
                                                render_panel_menu_items(
                                                    ui,
                                                    PanelMenu::AuxKb,
                                                    modern,
                                                    audio,
                                                );
                                            }
                                            SettingsTab::Extern => {
                                                render_panel_menu_items(
                                                    ui,
                                                    PanelMenu::Extern,
                                                    modern,
                                                    audio,
                                                );
                                            }
                                            SettingsTab::Organize => {
                                                render_panel_menu_items(
                                                    ui,
                                                    PanelMenu::Organize,
                                                    modern,
                                                    audio,
                                                );
                                            }
                                        }
                                    });
                                });
                        });
                    });
            });
        });
    modern.settings_open = open;
}

fn render_library_tab(
    ui: &mut Ui,
    modern: &mut ModernUiState,
    library: &mut BackupLibraryState,
    os_update: &mut OsUpdatePanel,
    fw_ok: bool,
    bank_ok: bool,
    now: f64,
) {
    let pick_busy = modern.is_file_pick_open();
    let fw_badge = if fw_ok {
        ("Loaded", ACCENT_FX)
    } else {
        ("Not Loaded", ACCENT_ORGAN)
    };
    settings_card(ui, "FIRMWARE / OS UPDATER", Some(fw_badge), |ui| {
        setting_row(ui, "OS Image (.exe / .dmg / .bin)", |ui| {
            #[cfg(feature = "picker")]
            if ui
                .add_enabled(
                    !pick_busy,
                    egui::Button::new(
                        egui::RichText::new(if pick_busy {
                            "Opening..."
                        } else {
                            "Select File..."
                        })
                        .size(10.5)
                        .color(theme::text_primary()),
                    )
                    .min_size(Vec2::new(92.0, 26.0))
                    .fill(theme::bg_surface_2())
                    .stroke(Stroke::new(1.0_f32, theme::border_strong()))
                    .corner_radius(CornerRadius::same(5)),
                )
                .on_hover_cursor(egui::CursorIcon::PointingHand)
                .clicked()
            {
                modern.start_file_pick(PickTarget::Firmware);
            }
        });
        let (fw_path_submitted, fw_paste_err) = path_input_row(
            ui,
            &mut modern.firmware_path_input,
            "Paste path or drop OS updater file...",
            "Load",
        );
        if let Some(msg) = fw_paste_err {
            modern.show_toast(msg, now);
        }
        if fw_path_submitted {
            let p = modern.firmware_path_input.clone();
            apply_firmware_path(&p, modern, os_update, now);
        }
        if fw_ok {
            ui.label(
                egui::RichText::new(os_update.summary())
                    .size(10.0)
                    .color(theme::text_secondary()),
            );
        } else if let Some(msg) = os_update.message() {
            ui.label(
                egui::RichText::new(msg)
                    .size(10.0)
                    .color(theme::text_secondary()),
            );
        }
        // Dashed drag & drop hint zone matching the HTML mockup
        dashed_drop_zone(
            ui,
            "Drag & drop OS updater anywhere on the window to extract DSP tables locally",
        );
    });

    let open_banks: Vec<std::path::PathBuf> = library
        .bank_paths()
        .into_iter()
        .map(Path::to_path_buf)
        .collect();
    let bank_badge_lbl = if open_banks.len() > 1 {
        format!("{} Merged", open_banks.len())
    } else if bank_ok {
        "Loaded".to_string()
    } else {
        "Not Loaded".to_string()
    };
    let bank_badge = (
        bank_badge_lbl.as_str(),
        if bank_ok { ACCENT_FX } else { ACCENT_ORGAN },
    );
    settings_card(
        ui,
        "SOUND BANK (.NS4B) & SAMPLE PACKS",
        Some(bank_badge),
        |ui| {
            setting_row(ui, "Primary Sound Bank", |ui| {
                #[cfg(feature = "picker")]
                if ui
                    .add_enabled(
                        !pick_busy,
                        egui::Button::new(
                            egui::RichText::new(if pick_busy {
                                "Opening..."
                            } else {
                                "Select .ns4b..."
                            })
                            .size(10.5)
                            .color(theme::text_primary()),
                        )
                        .min_size(Vec2::new(92.0, 26.0))
                        .fill(theme::bg_surface_2())
                        .stroke(Stroke::new(1.0_f32, theme::border_strong()))
                        .corner_radius(CornerRadius::same(5)),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .clicked()
                {
                    modern.start_file_pick(PickTarget::PrimaryBank);
                }
            });
            let (bank_path_submitted, bank_paste_err) = path_input_row(
                ui,
                &mut modern.bank_path_input,
                "Paste path or drop .ns4b Sound Bank...",
                "Load Bank",
            );
            if let Some(msg) = bank_paste_err {
                modern.show_toast(msg, now);
            }
            if bank_path_submitted {
                let cleaned = crate::clipboard::clean_pasted_path(&modern.bank_path_input);
                apply_primary_bank_path(Path::new(&cleaned), modern, library, now);
            }
            row_divider(ui);
            setting_row(ui, "Merge Additional Bank / Sample Pack", |ui| {
                #[cfg(feature = "picker")]
                if ui
                    .add_enabled(
                        !pick_busy,
                        egui::Button::new(
                            egui::RichText::new(if pick_busy {
                                "Opening..."
                            } else {
                                "+ Add / Merge .ns4b..."
                            })
                            .size(10.5)
                            .color(ACCENT_PIANO),
                        )
                        .min_size(Vec2::new(142.0, 26.0))
                        .fill(dim_accent(ACCENT_PIANO, 26))
                        .stroke(Stroke::new(1.0_f32, dim_accent(ACCENT_PIANO, 150)))
                        .corner_radius(CornerRadius::same(5)),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                    .on_hover_text(
                        "Merge another .ns4b bank or sample pack (deduplicates & renames conflicts)",
                    )
                    .clicked()
                {
                    modern.start_file_pick(PickTarget::MergeBank);
                }
                #[cfg(not(feature = "picker"))]
                ui.label(
                    egui::RichText::new("Drop .ns4b files onto window to merge")
                        .size(10.0)
                        .color(TEXT_MUTED),
                );
            });
            if !open_banks.is_empty() {
                row_divider(ui);
                let mut remove_idx: Option<usize> = None;
                for (idx, path) in open_banks.iter().enumerate() {
                    let fname = path
                        .file_name()
                        .and_then(|s| s.to_str())
                        .unwrap_or("bank.ns4b");
                    let (role, accent) = if idx == 0 {
                        ("Primary", ACCENT_FX)
                    } else {
                        ("Merged", ACCENT_PIANO)
                    };
                    ui.allocate_ui_with_layout(
                        Vec2::new(ui.available_width(), 24.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.spacing_mut().item_spacing.x = 8.0;
                            let (badge_rect, _) =
                                ui.allocate_exact_size(Vec2::new(50.0, 18.0), Sense::hover());
                            let bp = ui.painter();
                            bp.rect(
                                badge_rect,
                                CornerRadius::same(5),
                                dim_accent(accent, 28),
                                Stroke::new(1.0_f32, dim_accent(accent, 145)),
                                egui::StrokeKind::Inside,
                            );
                            bp.text(
                                badge_rect.center(),
                                Align2::CENTER_CENTER,
                                role,
                                FontId::proportional(9.5),
                                accent,
                            );
                            ui.label(
                                egui::RichText::new(fname)
                                    .size(10.5)
                                    .color(theme::text_primary()),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let (rm_rect, rm_resp) = ui
                                        .allocate_exact_size(Vec2::new(22.0, 22.0), Sense::click());
                                    let rm_resp = rm_resp
                                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                                        .on_hover_text(format!("Remove {fname}"));
                                    let rp = ui.painter();
                                    let warn = crate::modern_ui::theme::ACCENT_WARN;
                                    let fill = if rm_resp.hovered() {
                                        dim_accent(warn, 38)
                                    } else {
                                        theme::bg_surface_2()
                                    };
                                    let border = if rm_resp.hovered() {
                                        warn
                                    } else {
                                        theme::border_subtle()
                                    };
                                    let ink = if rm_resp.hovered() { warn } else { TEXT_MUTED };
                                    rp.rect(
                                        rm_rect,
                                        CornerRadius::same(5),
                                        fill,
                                        Stroke::new(1.0_f32, border),
                                        egui::StrokeKind::Inside,
                                    );
                                    let c = rm_rect.center();
                                    let d = 3.8;
                                    let st = Stroke::new(1.5_f32, ink);
                                    rp.line_segment(
                                        [Pos2::new(c.x - d, c.y - d), Pos2::new(c.x + d, c.y + d)],
                                        st,
                                    );
                                    rp.line_segment(
                                        [Pos2::new(c.x + d, c.y - d), Pos2::new(c.x - d, c.y + d)],
                                        st,
                                    );
                                    if rm_resp.clicked() {
                                        remove_idx = Some(idx);
                                    }
                                },
                            );
                        },
                    );
                }
                if let Some(idx) = remove_idx {
                    if let Err(e) = library.remove_bank_at(idx) {
                        modern.show_toast(format!("Error: {e}"), now);
                    } else {
                        let all: Vec<String> = library
                            .bank_paths()
                            .into_iter()
                            .map(|b| b.display().to_string())
                            .collect();
                        modern.bank_path_input = all.first().cloned().unwrap_or_default();
                        modern.extra_bank_paths = all.into_iter().skip(1).collect();
                        let first = modern.bank_path_input.trim();
                        if first.is_empty() {
                            if let Some(cfg) = nord_core::user_config::default_config_path() {
                                let _ = nord_core::library_setting::clear(&cfg);
                            }
                        } else {
                            crate::modern_ui::persist::persist_library_path(Path::new(first));
                        }
                        modern.show_toast("Removed bank from catalog", now);
                    }
                }
            }
            if let Some(summary) = library.manifest_summary.as_deref() {
                ui.label(
                    egui::RichText::new(summary)
                        .size(10.0)
                        .color(theme::text_secondary()),
                );
            }
            row_divider(ui);
            setting_row(ui, "Auto-load saved banks on startup", |ui| {
                if status_toggle_pill(ui, modern.auto_load_banks) {
                    modern.auto_load_banks = !modern.auto_load_banks;
                    modern.show_toast(
                        if modern.auto_load_banks {
                            "Auto-load saved banks: ON"
                        } else {
                            "Auto-load saved banks: OFF"
                        },
                        now,
                    );
                }
            });
        },
    );

    // Optional manual path entry fallback when picker is disabled
    #[cfg(not(feature = "picker"))]
    {
        let _ = Path::new("");
    }
    #[cfg(feature = "picker")]
    {
        let _ = Path::new("");
    }
}

fn render_audio_tab(ui: &mut Ui, modern: &mut ModernUiState, audio: &AudioHandle, now: f64) {
    settings_card(
        ui,
        "AUDIO DEVICE (INDEPENDENT OF SYSTEM DEFAULT · #739)",
        None,
        |ui| {
            if let Some(devs) = audio.audio_devices() {
                if let Some(chosen) = audio_devices::show_selector(ui, "settings_audio_dev", devs) {
                    modern.show_toast(format!("Switched audio output to {chosen}"), now);
                }
            } else {
                ui.label(
                    egui::RichText::new("Audio device selector is active in standalone mode.")
                        .size(11.0)
                        .color(theme::text_secondary()),
                );
            }
        },
    );
    settings_card(ui, "LIVE OUTPUT METER", None, |ui| {
        crate::audio::meter_ui::show(ui, audio.meter());
    });
}

/// Left-aligned sidebar nav button with optional right-aligned status pill (`Setup` / `Ready`).
fn nav_tab_button(ui: &mut Ui, label: &str, active: bool, pill: Option<(&str, Color32)>) -> bool {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 28.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    let fill = if active {
        dim_accent(ACCENT_PIANO, 30)
    } else if resp.hovered() {
        theme::bg_surface_2()
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        p.rect_filled(rect, CornerRadius::same(6), fill);
    }
    let text_col = if active {
        ACCENT_PIANO
    } else if resp.hovered() {
        theme::text_primary()
    } else {
        theme::text_secondary()
    };
    p.text(
        Pos2::new(rect.left() + 10.0, rect.center().y),
        Align2::LEFT_CENTER,
        label,
        FontId::proportional(11.0),
        text_col,
    );
    if let Some((pill_txt, accent)) = pill {
        let pill_rect = Rect::from_min_size(
            Pos2::new(rect.right() - 48.0, rect.center().y - 9.0),
            Vec2::new(42.0, 18.0),
        );
        p.rect(
            pill_rect,
            CornerRadius::same(6),
            dim_accent(accent, 30),
            Stroke::new(1.0_f32, dim_accent(accent, 155)),
            egui::StrokeKind::Inside,
        );
        p.text(
            pill_rect.center(),
            Align2::CENTER_CENTER,
            pill_txt,
            FontId::proportional(9.0),
            accent,
        );
    }
    resp.clicked()
}

/// HTML `.sub-panel` settings card with uppercase title + optional right-aligned status pill.
fn settings_card(
    ui: &mut Ui,
    title: &str,
    badge: Option<(&str, Color32)>,
    body: impl FnOnce(&mut Ui),
) {
    egui::Frame::NONE
        .fill(theme::bg_inset())
        .stroke(Stroke::new(1.0_f32, theme::border_subtle()))
        .corner_radius(CornerRadius::same(8))
        .inner_margin(egui::Margin::symmetric(14, 10))
        .show(ui, |ui| {
            ui.vertical(|ui| {
                ui.set_width(ui.available_width());
                ui.spacing_mut().item_spacing.y = 8.0;
                ui.allocate_ui_with_layout(
                    Vec2::new(ui.available_width(), 18.0),
                    egui::Layout::left_to_right(egui::Align::Center),
                    |ui| {
                        ui.label(
                            egui::RichText::new(title)
                                .size(9.5)
                                .strong()
                                .color(TEXT_MUTED),
                        );
                        if let Some((b_txt, accent)) = badge {
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    let bw = (b_txt.len() as f32 * 5.8 + 16.0).max(54.0);
                                    let (r, _) =
                                        ui.allocate_exact_size(Vec2::new(bw, 18.0), Sense::hover());
                                    let p = ui.painter();
                                    p.rect(
                                        r,
                                        CornerRadius::same(9),
                                        dim_accent(accent, 30),
                                        Stroke::new(1.0_f32, dim_accent(accent, 160)),
                                        egui::StrokeKind::Inside,
                                    );
                                    p.text(
                                        r.center(),
                                        Align2::CENTER_CENTER,
                                        b_txt,
                                        FontId::proportional(9.5),
                                        accent,
                                    );
                                },
                            );
                        }
                    },
                );
                body(ui);
            });
        });
}

fn setting_row(ui: &mut Ui, label: &str, right: impl FnOnce(&mut Ui)) {
    ui.allocate_ui_with_layout(
        Vec2::new(ui.available_width(), 26.0),
        egui::Layout::left_to_right(egui::Align::Center),
        |ui| {
            ui.label(
                egui::RichText::new(label)
                    .size(11.0)
                    .color(theme::text_primary()),
            );
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), right);
        },
    );
}

fn row_divider(ui: &mut Ui) {
    let w = ui.available_width();
    let (r, _) = ui.allocate_exact_size(Vec2::new(w, 1.0), Sense::hover());
    ui.painter()
        .rect_filled(r, 0.0, Color32::from_rgba_unmultiplied(255, 255, 255, 14));
}

fn action_button(ui: &mut Ui, label: &str) -> egui::Response {
    ui.add_sized(
        [92.0, 26.0],
        egui::Button::new(
            egui::RichText::new(label)
                .size(10.5)
                .color(theme::text_primary()),
        )
        .fill(theme::bg_surface_2())
        .stroke(Stroke::new(1.0_f32, theme::border_strong()))
        .corner_radius(CornerRadius::same(5)),
    )
    .on_hover_cursor(egui::CursorIcon::PointingHand)
}

fn path_input_row(
    ui: &mut Ui,
    value: &mut String,
    hint: &str,
    load_label: &str,
) -> (bool, Option<&'static str>) {
    let mut submit = false;
    let mut paste_err = None;
    ui.horizontal(|ui| {
        ui.spacing_mut().item_spacing.x = 6.0;
        let field_w = (ui.available_width() - 144.0).max(120.0);
        let edit = ui.add(
            egui::TextEdit::singleline(value)
                .hint_text(hint)
                .margin(egui::Margin::symmetric(8, 5))
                .desired_width(field_w),
        );
        if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
            submit = true;
        }
        let mut do_paste = false;
        edit.context_menu(|ui| {
            if ui.button("Paste path").clicked() {
                do_paste = true;
                ui.close_menu();
            }
        });
        if ui
            .add_sized(
                [54.0, 24.0],
                egui::Button::new(
                    egui::RichText::new("Paste")
                        .size(10.0)
                        .color(theme::text_primary()),
                )
                .fill(theme::bg_surface_2())
                .stroke(Stroke::new(1.0_f32, theme::border_strong()))
                .corner_radius(CornerRadius::same(5)),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            do_paste = true;
        }
        if do_paste {
            paste_err = paste_into_input(value);
        }
        if ui
            .add_sized(
                [76.0, 24.0],
                egui::Button::new(
                    egui::RichText::new(load_label)
                        .size(10.0)
                        .color(theme::text_primary()),
                )
                .fill(theme::bg_surface_2())
                .stroke(Stroke::new(1.0_f32, theme::border_strong()))
                .corner_radius(CornerRadius::same(5)),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand)
            .clicked()
        {
            submit = true;
        }
    });
    (submit, paste_err)
}

fn status_toggle_pill(ui: &mut Ui, on: bool) -> bool {
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(34.0, 20.0), Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    let fill = if on {
        dim_accent(ACCENT_PIANO, 44)
    } else {
        theme::bg_surface_2()
    };
    let border = if on {
        ACCENT_PIANO
    } else {
        theme::border_subtle()
    };
    let txt_col = if on { ACCENT_PIANO } else { TEXT_MUTED };
    p.rect(
        rect,
        CornerRadius::same(4),
        fill,
        Stroke::new(1.0_f32, border),
        egui::StrokeKind::Inside,
    );
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        if on { "ON" } else { "OFF" },
        FontId::proportional(9.5),
        txt_col,
    );
    resp.clicked()
}

/// Sleek custom horizontal UI Scale slider (`0.85..=1.40`, 5% steps).
/// Stages the drag value while dragging and commits on release/click so rescaling the window
/// never shifts the slider underneath the cursor mid-drag.
fn modern_scale_slider(ui: &mut Ui, scale: &mut f32) {
    let min_v = 0.85_f32;
    let max_v = 1.40_f32;
    let drag_id = egui::Id::new("ndm1_ui_scale_drag_preview");
    let staged: Option<f32> = ui.ctx().data(|d| d.get_temp::<f32>(drag_id));
    let display_v = staged.unwrap_or(*scale).clamp(min_v, max_v);

    // Track (144px wide, 22px hit target)
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(144.0, 22.0), Sense::click_and_drag());
    let resp = resp
        .on_hover_cursor(egui::CursorIcon::PointingHand)
        .on_hover_text("Drag or click to set UI scale (applies on release)");

    let compute_val = |pos_x: f32| -> f32 {
        let pad = 7.0;
        let t =
            ((pos_x - (rect.left() + pad)) / (rect.width() - pad * 2.0).max(1.0)).clamp(0.0, 1.0);
        let raw = min_v + t * (max_v - min_v);
        ((raw / 0.05).round() * 0.05).clamp(min_v, max_v)
    };

    let mut shown = display_v;
    if resp.dragged() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let v = compute_val(pos.x);
            ui.ctx().data_mut(|d| d.insert_temp::<f32>(drag_id, v));
            shown = v;
        }
    } else if resp.drag_stopped() {
        let commit = staged.or_else(|| resp.interact_pointer_pos().map(|p| compute_val(p.x)));
        if let Some(v) = commit {
            *scale = v;
            shown = v;
        }
        ui.ctx().data_mut(|d| d.remove_temp::<f32>(drag_id));
    } else if resp.clicked() {
        if let Some(pos) = resp.interact_pointer_pos() {
            let v = compute_val(pos.x);
            *scale = v;
            shown = v;
        }
        ui.ctx().data_mut(|d| d.remove_temp::<f32>(drag_id));
    }

    let p = ui.painter();
    let pad = 7.0;
    let track_rect = Rect::from_min_max(
        Pos2::new(rect.left() + pad, rect.center().y - 2.5),
        Pos2::new(rect.right() - pad, rect.center().y + 2.5),
    );
    p.rect(
        track_rect,
        CornerRadius::same(3),
        theme::bg_inset(),
        Stroke::new(1.0_f32, theme::border_subtle()),
        egui::StrokeKind::Inside,
    );
    let frac = ((shown - min_v) / (max_v - min_v)).clamp(0.0, 1.0);
    let thumb_x = track_rect.left() + frac * track_rect.width();
    if thumb_x > track_rect.left() + 1.0 {
        let fill_rect = Rect::from_min_max(track_rect.min, Pos2::new(thumb_x, track_rect.bottom()));
        p.rect_filled(fill_rect, CornerRadius::same(3), ACCENT_PIANO);
    }
    let thumb_c = Pos2::new(thumb_x, rect.center().y);
    let r = if resp.hovered() || resp.dragged() {
        6.5
    } else {
        5.8
    };
    p.circle_filled(thumb_c, r, Color32::WHITE);
    p.circle_stroke(thumb_c, r, Stroke::new(1.6_f32, ACCENT_PIANO));

    // Crisp monospace % pill readout (to the left of the track in right_to_left layout)
    let (val_rect, _) = ui.allocate_exact_size(Vec2::new(42.0, 22.0), Sense::hover());
    let vp = ui.painter();
    vp.rect(
        val_rect,
        CornerRadius::same(5),
        theme::bg_inset(),
        Stroke::new(
            1.0_f32,
            if staged.is_some() {
                ACCENT_PIANO
            } else {
                theme::border_subtle()
            },
        ),
        egui::StrokeKind::Inside,
    );
    vp.text(
        val_rect.center(),
        Align2::CENTER_CENTER,
        format!("{}%", (shown * 100.0).round() as u32),
        FontId::monospace(10.0),
        if staged.is_some() {
            ACCENT_PIANO
        } else {
            theme::text_primary()
        },
    );
}

fn dashed_drop_zone(ui: &mut Ui, text: &str) {
    let w = ui.available_width();
    let (rect, _) = ui.allocate_exact_size(Vec2::new(w, 34.0), Sense::hover());
    let p = ui.painter();
    p.rect_filled(rect, CornerRadius::same(6), theme::bg_inset());
    // Subtle dashed border segments along top, bottom, left, right
    let dash_col = theme::border_strong();
    let stroke = Stroke::new(1.0_f32, dash_col);
    let step = 7.0_f32;
    let dash = 4.0_f32;
    let mut x = rect.left() + 4.0;
    while x < rect.right() - 4.0 {
        let x2 = (x + dash).min(rect.right() - 4.0);
        p.line_segment(
            [Pos2::new(x, rect.top()), Pos2::new(x2, rect.top())],
            stroke,
        );
        p.line_segment(
            [Pos2::new(x, rect.bottom()), Pos2::new(x2, rect.bottom())],
            stroke,
        );
        x += step;
    }
    let mut y = rect.top() + 4.0;
    while y < rect.bottom() - 4.0 {
        let y2 = (y + dash).min(rect.bottom() - 4.0);
        p.line_segment(
            [Pos2::new(rect.left(), y), Pos2::new(rect.left(), y2)],
            stroke,
        );
        p.line_segment(
            [Pos2::new(rect.right(), y), Pos2::new(rect.right(), y2)],
            stroke,
        );
        y += step;
    }
    p.text(
        rect.center(),
        Align2::CENTER_CENTER,
        text,
        FontId::proportional(10.0),
        TEXT_MUTED,
    );
}

fn render_panel_menu_items(
    ui: &mut Ui,
    menu: PanelMenu,
    modern: &mut ModernUiState,
    audio: &AudioHandle,
) {
    let pages = panel_menus::pages_of(menu);
    for page in pages {
        let title = format!("{} (P.{})", page.title.to_uppercase(), page.page);
        settings_card(ui, &title, None, |ui| {
            let item_count = page.items.len();
            for (idx, item) in page.items.iter().enumerate() {
                let cur = *modern.menu_values.entry(item.id).or_insert(item.default);
                let mut next: Option<MenuValue> = None;
                setting_row(ui, item.label, |ui| match item.kind {
                    ItemKind::Toggle => {
                        let on = matches!(cur, MenuValue::Bool(true));
                        if status_toggle_pill(ui, on) {
                            next = Some(MenuValue::Bool(!on));
                        }
                    }
                    ItemKind::Enum(choices) => {
                        let mut sel = match cur {
                            MenuValue::Index(i) => i.min(choices.len().saturating_sub(1)),
                            _ => 0,
                        };
                        let opts: Vec<(&str, usize)> =
                            choices.iter().enumerate().map(|(i, s)| (*s, i)).collect();
                        let sel_id = format!("modern_menu_sel_{:?}", item.id);
                        if modern_select(ui, &sel_id, &mut sel, &opts, 156.0, ACCENT_PIANO) {
                            next = Some(MenuValue::Index(sel));
                        }
                    }
                    ItemKind::Int { min, max, step } => {
                        let mut v = match cur {
                            MenuValue::Int(i) => i,
                            _ => min,
                        };
                        if ui
                            .add(
                                egui::DragValue::new(&mut v)
                                    .range(min..=max)
                                    .speed(step.max(1) as f64),
                            )
                            .changed()
                        {
                            next = Some(MenuValue::Int(v));
                        }
                    }
                    ItemKind::Float { min, max, step } => {
                        let mut v = match cur {
                            MenuValue::Float(f) => f,
                            _ => min,
                        };
                        if ui
                            .add(
                                egui::DragValue::new(&mut v)
                                    .range(min..=max)
                                    .speed(f64::from(step.max(0.1)))
                                    .fixed_decimals(1),
                            )
                            .changed()
                        {
                            next = Some(MenuValue::Float(v));
                        }
                    }
                    ItemKind::Action => {
                        if action_button(ui, "Run").clicked() {
                            next = Some(MenuValue::None);
                        }
                    }
                });
                if let Some(val) = next {
                    modern.menu_values.insert(item.id, val);
                    audio.send_command(AudioCommand::Program(ProgramEdit::Settings(
                        SettingsEdit {
                            id: item.id,
                            value: val,
                        },
                    )));
                }
                if idx + 1 < item_count {
                    row_divider(ui);
                }
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_drawer_renders_all_tabs_cleanly() {
        let ctx = egui::Context::default();
        let (audio, _rx) = AudioHandle::new();
        let mut modern = ModernUiState::new(true);
        modern.settings_open = true;
        let mut library = BackupLibraryState::new();
        let mut os_update = OsUpdatePanel::new(None, None);
        for tab in SettingsTab::ALL {
            modern.settings_tab = tab;
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                render_settings_drawer(ctx, &mut modern, &audio, &mut library, &mut os_update);
            });
        }
    }
}
