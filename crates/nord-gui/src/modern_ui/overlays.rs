//! In-window overlays for the ND Matrix 1 Modern VST UI (zero OS pop-up windows):
//! 1. Preset Browser (Scope tabs, Search, Favorites, Programs/Pianos/Samples/User Presets)
//! 2. Save / Create Preset Modal
//! 3. 10-Section Settings Sidebar (wired to AudioDevices #739, MidiPorts, OsUpdatePanel, Library)
//! 4. Auto-Opening First-Run Quick Setup Wizard

use super::state::{BrowserScope, ModernUiState, SettingsTab};
use super::theme::{
    dim_accent, ACCENT_FX, ACCENT_GOLD, ACCENT_ORGAN, ACCENT_PIANO, ACCENT_SYNTH, BG_INSET,
    BORDER_SUBTLE, TEXT_MUTED, TEXT_SECONDARY,
};
use super::widgets::{chip_button, m1_badge};
use crate::audio::{
    audio_devices, midi_ports, AudioCommand, AudioHandle, ProgramEdit, SettingsEdit,
};
use crate::library::BackupLibraryState;
use crate::os_update_panel::OsUpdatePanel;
use crate::panel::Stage4PanelState;
use egui::{Color32, CornerRadius, Stroke, Ui, Vec2};
use nord_panel::menus::{self as panel_menus, ItemKind, Menu as PanelMenu, Value as MenuValue};
use std::path::Path;

#[cfg(feature = "picker")]
fn pick_firmware_file() -> Option<std::path::PathBuf> {
    rfd::FileDialog::new()
        .set_title("Select Stage 4 OS Update / Firmware File")
        .add_filter("OS Updater / Firmware", &["exe", "dmg", "bin", "zip"])
        .pick_file()
}

#[cfg(feature = "picker")]
fn pick_bank_file() -> Option<std::path::PathBuf> {
    rfd::FileDialog::new()
        .set_title("Select Sound Bank (.ns4b)")
        .add_filter("Sound Bank", &["ns4b"])
        .pick_file()
}

fn paint_backdrop(ctx: &egui::Context, id: &str, alpha: u8, allow_click_close: bool) -> bool {
    let screen = ctx.screen_rect();
    let mut clicked_outside = false;
    egui::Area::new(egui::Id::new(id))
        .fixed_pos(screen.min)
        .order(egui::Order::Middle)
        .show(ctx, |ui| {
            let resp = ui.allocate_response(screen.size(), egui::Sense::click());
            ui.painter().rect_filled(
                screen,
                0.0,
                Color32::from_rgba_unmultiplied(6, 8, 13, alpha),
            );
            if allow_click_close && resp.clicked() {
                clicked_outside = true;
            }
        });
    clicked_outside
}

/// Renders the In-Window Preset Browser (Kontakt / Serum 2 style).
pub fn render_preset_browser(
    ctx: &egui::Context,
    state: &mut Stage4PanelState,
    modern: &mut ModernUiState,
    audio: &AudioHandle,
    library: &mut BackupLibraryState,
) {
    if !modern.browser_open {
        return;
    }
    if paint_backdrop(ctx, "modern_browser_bg", 175, true) {
        modern.browser_open = false;
        return;
    }

    let now = ctx.input(|i| i.time);
    let mut keep_open = modern.browser_open;
    egui::Window::new("ND Matrix 1 — Preset Browser")
        .id(egui::Id::new("modern_preset_browser"))
        .title_bar(false)
        .collapsible(false)
        .resizable(true)
        .default_size(Vec2::new(880.0, 500.0))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            // Top bar: Scope tabs, Search, Favorites, +New, Close
            ui.horizontal(|ui| {
                for (lbl, sc) in [
                    ("All Programs", BrowserScope::All),
                    ("Organ", BrowserScope::Organ),
                    ("Piano", BrowserScope::Piano),
                    ("Synth", BrowserScope::Synth),
                ] {
                    if chip_button(ui, lbl, modern.browser_scope == sc, ACCENT_PIANO).clicked() {
                        modern.browser_scope = sc;
                    }
                }
                ui.add(
                    egui::TextEdit::singleline(&mut modern.browser_query)
                        .hint_text("Search presets, pianos, or samples...")
                        .desired_width(220.0),
                );
                if chip_button(ui, "* Favorites", modern.browser_fav_only, ACCENT_GOLD).clicked() {
                    modern.browser_fav_only = !modern.browser_fav_only;
                }
                if ui.button("+ New").clicked() {
                    modern.browser_open = false;
                    modern.save_modal_open = true;
                    modern.save_name = "Init Program".to_string();
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("X").clicked() {
                        keep_open = false;
                    }
                });
            });
            ui.separator();

            // Multi-column results
            let query = modern.browser_query.trim().to_ascii_lowercase();
            let mut load_program: Option<String> = None;
            let mut load_piano: Option<String> = None;
            let mut load_sample: Option<String> = None;
            let mut load_user_idx: Option<usize> = None;
            let mut toggle_fav_key: Option<String> = None;
            let mut select_key: Option<String> = None;

            egui::ScrollArea::vertical()
                .max_height(380.0)
                .show(ui, |ui| {
                    // User Presets
                    if !modern.user_presets.is_empty() {
                        ui.label(
                            egui::RichText::new("USER LIBRARY")
                                .size(9.0)
                                .strong()
                                .color(ACCENT_PIANO),
                        );
                        for (idx, up) in modern.user_presets.iter().enumerate() {
                            if !query.is_empty()
                                && !up.name.to_ascii_lowercase().contains(&query)
                                && !up.id.to_ascii_lowercase().contains(&query)
                            {
                                continue;
                            }
                            let is_fav = modern.favorites.contains(&up.id);
                            if modern.browser_fav_only && !is_fav {
                                continue;
                            }
                            ui.horizontal(|ui| {
                                let star = if is_fav { "*" } else { "o" };
                                if ui
                                    .add(
                                        egui::Button::new(
                                            egui::RichText::new(star).color(if is_fav {
                                                ACCENT_GOLD
                                            } else {
                                                TEXT_MUTED
                                            }),
                                        )
                                        .frame(false),
                                    )
                                    .clicked()
                                {
                                    toggle_fav_key = Some(up.id.clone());
                                }
                                let sel = modern.browser_selected.as_deref() == Some(&up.id);
                                if ui
                                    .selectable_label(
                                        sel,
                                        format!("{}   {}   [{}]", up.id, up.name, up.category),
                                    )
                                    .clicked()
                                {
                                    select_key = Some(up.id.clone());
                                    load_user_idx = Some(idx);
                                }
                            });
                        }
                        ui.separator();
                    }

                    // Archive Programs / Pianos / Samples from BackupLibraryState
                    match modern.browser_scope {
                        BrowserScope::All | BrowserScope::Organ => {
                            ui.label(
                                egui::RichText::new(format!(
                                    "ARCHIVE PROGRAMS ({})",
                                    library.programs.len()
                                ))
                                .size(9.0)
                                .strong()
                                .color(TEXT_MUTED),
                            );
                            if library.programs.is_empty() {
                                ui.label(
                                    egui::RichText::new(
                                        "No .ns4b Sound Bank loaded yet. Open Setup to load factory & user programs.",
                                    )
                                    .size(10.0)
                                    .color(TEXT_SECONDARY),
                                );
                            }
                            for entry in &library.programs {
                                if !query.is_empty()
                                    && !entry.to_ascii_lowercase().contains(&query)
                                {
                                    continue;
                                }
                                let is_fav = modern.favorites.contains(entry);
                                if modern.browser_fav_only && !is_fav {
                                    continue;
                                }
                                ui.horizontal(|ui| {
                                    if ui
                                        .add(
                                            egui::Button::new(
                                                egui::RichText::new(if is_fav { "*" } else { "o" })
                                                    .color(if is_fav {
                                                        ACCENT_GOLD
                                                    } else {
                                                        TEXT_MUTED
                                                    }),
                                            )
                                            .frame(false),
                                        )
                                        .clicked()
                                    {
                                        modern.toggle_favorite(entry);
                                    }
                                    let sel = modern.browser_selected.as_deref() == Some(entry);
                                    if ui.selectable_label(sel, entry).clicked() {
                                        modern.browser_selected = Some(entry.clone());
                                        load_program = Some(entry.clone());
                                    }
                                });
                            }
                        }
                        BrowserScope::Piano => {
                            ui.label(
                                egui::RichText::new(format!(
                                    "PIANO LIBRARY ({})",
                                    library.pianos.len()
                                ))
                                .size(9.0)
                                .strong()
                                .color(ACCENT_PIANO),
                            );
                            for entry in &library.pianos {
                                if !query.is_empty()
                                    && !entry.to_ascii_lowercase().contains(&query)
                                {
                                    continue;
                                }
                                if ui.selectable_label(false, entry).clicked() {
                                    load_piano = Some(entry.clone());
                                }
                            }
                        }
                        BrowserScope::Synth => {
                            ui.label(
                                egui::RichText::new(format!(
                                    "SYNTH SAMPLES ({})",
                                    library.samples.len()
                                ))
                                .size(9.0)
                                .strong()
                                .color(ACCENT_SYNTH),
                            );
                            for entry in &library.samples {
                                if !query.is_empty()
                                    && !entry.to_ascii_lowercase().contains(&query)
                                {
                                    continue;
                                }
                                if ui.selectable_label(false, entry).clicked() {
                                    load_sample = Some(entry.clone());
                                }
                            }
                        }
                    }
                });

            if let Some(k) = toggle_fav_key {
                modern.toggle_favorite(&k);
            }
            if let Some(k) = select_key {
                modern.browser_selected = Some(k);
            }
            if let Some(idx) = load_user_idx {
                let up = modern.user_presets[idx].clone();
                state.prog_id = up.id.clone();
                state.prog_title = up.name.clone();
                state.organ_drawbars = up.drawbars;
                state.synth_cutoff = up.synth_cutoff;
                state.synth_resonance = up.synth_res;
                audio.send_command(AudioCommand::SetDrawbars(state.organ_drawbars));
                audio.send_command(AudioCommand::SetSynthCutoff(state.synth_cutoff));
                audio.send_command(AudioCommand::SetSynthResonance(state.synth_resonance));
                modern.dirty = false;
                modern.show_toast(format!("Loaded {} · {}", up.id, up.name), now);
                if !modern.browser_keep_open {
                    keep_open = false;
                }
            }
            if let Some(entry) = load_program {
                library.load_program_entry(&entry, state, audio);
                modern.dirty = false;
                modern.show_toast(format!("Loaded program {entry}"), now);
                if !modern.browser_keep_open {
                    keep_open = false;
                }
            }
            if let Some(entry) = load_piano {
                library.request_piano_entry(&entry);
                modern.show_toast(format!("Loading piano {entry}..."), now);
                if !modern.browser_keep_open {
                    keep_open = false;
                }
            }
            if let Some(entry) = load_sample {
                library.request_sample_entry(&entry);
                modern.show_toast(format!("Loading synth sample {entry}..."), now);
                if !modern.browser_keep_open {
                    keep_open = false;
                }
            }

            ui.separator();
            ui.horizontal(|ui| {
                ui.checkbox(&mut modern.browser_keep_open, "Keep open while auditioning");
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("Close").clicked() {
                        keep_open = false;
                    }
                });
            });
        });
    modern.browser_open = keep_open;
}

/// Renders the In-Window Save / Create Preset Modal.
pub fn render_save_modal(
    ctx: &egui::Context,
    state: &mut Stage4PanelState,
    modern: &mut ModernUiState,
) {
    if !modern.save_modal_open {
        return;
    }
    if paint_backdrop(ctx, "modern_save_bg", 175, true) {
        modern.save_modal_open = false;
        return;
    }
    let now = ctx.input(|i| i.time);
    let mut open = modern.save_modal_open;
    egui::Window::new("Save / Create Preset")
        .id(egui::Id::new("modern_save_modal"))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .default_size(Vec2::new(430.0, 260.0))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("Save / Create Preset")
                        .size(12.5)
                        .strong(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("X").clicked() {
                        open = false;
                    }
                });
            });
            ui.separator();
            ui.label(
                egui::RichText::new("PRESET NAME")
                    .size(8.5)
                    .strong()
                    .color(TEXT_MUTED),
            );
            ui.add(
                egui::TextEdit::singleline(&mut modern.save_name)
                    .hint_text("e.g. Velvet Grand & Analog Pad")
                    .desired_width(f32::INFINITY),
            );
            ui.horizontal(|ui| {
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("BANK")
                            .size(8.5)
                            .strong()
                            .color(TEXT_MUTED),
                    );
                    egui::ComboBox::from_id_salt("modern_save_bank")
                        .width(180.0)
                        .selected_text(&modern.save_bank)
                        .show_ui(ui, |ui| {
                            for b in [
                                "User Library",
                                "Bank A · Stage",
                                "Bank B · Electric",
                                "Bank C · Synth",
                            ] {
                                ui.selectable_value(&mut modern.save_bank, b.to_string(), b);
                            }
                        });
                });
                ui.vertical(|ui| {
                    ui.label(
                        egui::RichText::new("CATEGORY")
                            .size(8.5)
                            .strong()
                            .color(TEXT_MUTED),
                    );
                    egui::ComboBox::from_id_salt("modern_save_cat")
                        .width(180.0)
                        .selected_text(&modern.save_category)
                        .show_ui(ui, |ui| {
                            for c in [
                                "Split / Layer",
                                "Acoustic Piano",
                                "Electric Piano",
                                "B3 Organ",
                                "Synth Pad",
                                "Bass",
                            ] {
                                ui.selectable_value(&mut modern.save_category, c.to_string(), c);
                            }
                        });
                });
            });
            ui.label(
                egui::RichText::new("NOTES")
                    .size(8.5)
                    .strong()
                    .color(TEXT_MUTED),
            );
            ui.add(
                egui::TextEdit::multiline(&mut modern.save_notes)
                    .desired_rows(2)
                    .desired_width(f32::INFINITY),
            );
            ui.separator();
            ui.horizontal(|ui| {
                if ui.button("Cancel").clicked() {
                    open = false;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("Save as New Preset")
                                    .strong()
                                    .color(Color32::from_rgb(9, 11, 16)),
                            )
                            .fill(ACCENT_PIANO),
                        )
                        .clicked()
                    {
                        let id = modern.save_new_user_preset(
                            state.organ_drawbars,
                            state.synth_cutoff,
                            state.synth_resonance,
                        );
                        state.prog_id = id.clone();
                        state.prog_title = modern.user_presets[0].name.clone();
                        modern.show_toast(format!("Saved new preset {id}"), now);
                        open = false;
                    }
                });
            });
        });
    modern.save_modal_open = open;
}

/// Renders the 10-Section Settings Sidebar (Library & Firmware, Audio #739, System, Sound,
/// Output, Pedals, MIDI, Aux KB, Extern, Organize).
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
    egui::Window::new("ND Matrix 1 — Settings & Menus")
        .id(egui::Id::new("modern_settings_drawer"))
        .title_bar(false)
        .collapsible(false)
        .resizable(true)
        .default_size(Vec2::new(780.0, 470.0))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                ui.label(
                    egui::RichText::new("ND Matrix 1 — Settings & Engine Menus")
                        .size(12.0)
                        .strong(),
                );
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui.button("X").clicked() {
                        open = false;
                    }
                    if chip_button(ui, "Guided Setup...", false, ACCENT_ORGAN).clicked() {
                        open = false;
                        modern.setup_wizard_open = true;
                    }
                });
            });
            ui.separator();

            ui.horizontal_top(|ui| {
                // Left 10-section sidebar
                ui.vertical(|ui| {
                    ui.set_width(155.0);
                    for tab in SettingsTab::ALL {
                        let active = modern.settings_tab == tab;
                        if ui
                            .add_sized(
                                [150.0, 24.0],
                                egui::Button::new(
                                    egui::RichText::new(tab.label())
                                        .size(10.5)
                                        .color(if active { ACCENT_PIANO } else { TEXT_SECONDARY }),
                                )
                                .fill(if active {
                                    dim_accent(ACCENT_PIANO, 38)
                                } else {
                                    Color32::TRANSPARENT
                                })
                                .stroke(Stroke::NONE)
                                .corner_radius(CornerRadius::same(4)),
                            )
                            .clicked()
                        {
                            modern.settings_tab = tab;
                        }
                    }
                });

                ui.separator();

                // Right settings pane
                ui.vertical(|ui| {
                    ui.set_min_width(540.0);
                    match modern.settings_tab {
                        SettingsTab::Library => {
                            ui.label(
                                egui::RichText::new("FIRMWARE / OS UPDATER")
                                    .size(9.0)
                                    .strong()
                                    .color(TEXT_MUTED),
                            );
                            ui.label(os_update.summary());
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut modern.firmware_path_input)
                                        .hint_text("Path to OS updater (.exe / .dmg / .bin)")
                                        .desired_width(290.0),
                                );
                                #[cfg(feature = "picker")]
                                if ui.button("Browse...").clicked() {
                                    if let Some(p) = pick_firmware_file() {
                                        let s = p.display().to_string();
                                        modern.firmware_path_input = s.clone();
                                        os_update.use_file(&s);
                                        modern.show_toast("Firmware file selected", now);
                                    }
                                }
                                if ui.button("Use File").clicked() {
                                    let p = modern.firmware_path_input.clone();
                                    os_update.use_file(&p);
                                    modern.show_toast("Updated firmware path", now);
                                }
                            });
                            ui.separator();
                            ui.label(
                                egui::RichText::new("SOUND BANK (.ns4b)")
                                    .size(9.0)
                                    .strong()
                                    .color(TEXT_MUTED),
                            );
                            ui.label(
                                library
                                    .manifest_summary
                                    .as_deref()
                                    .unwrap_or("No .ns4b backup loaded"),
                            );
                            ui.horizontal(|ui| {
                                ui.add(
                                    egui::TextEdit::singleline(&mut modern.bank_path_input)
                                        .hint_text("Path to .ns4b sound bank")
                                        .desired_width(290.0),
                                );
                                #[cfg(feature = "picker")]
                                if ui.button("Browse...").clicked() {
                                    if let Some(p) = pick_bank_file() {
                                        modern.bank_path_input = p.display().to_string();
                                        match library.open_backup_path(&p) {
                                            Ok(()) => {
                                                modern.show_toast("Sound Bank (.ns4b) loaded!", now)
                                            }
                                            Err(e) => modern.show_toast(format!("Error: {e}"), now),
                                        }
                                    }
                                }
                                if ui.button("Load Bank").clicked() {
                                    let p = modern.bank_path_input.trim().trim_matches('"');
                                    match library.open_backup_path(Path::new(p)) {
                                        Ok(()) => {
                                            modern.show_toast("Sound Bank (.ns4b) loaded!", now)
                                        }
                                        Err(e) => modern.show_toast(format!("Error: {e}"), now),
                                    }
                                }
                            });
                        }
                        SettingsTab::Audio => {
                            ui.label(
                                egui::RichText::new(
                                    "AUDIO OUTPUT DEVICE (INDEPENDENT OF SYSTEM DEFAULT · #739)",
                                )
                                .size(9.0)
                                .strong()
                                .color(ACCENT_PIANO),
                            );
                            if let Some(devs) = audio.audio_devices() {
                                if let Some(chosen) =
                                    audio_devices::show_selector(ui, "settings_audio_dev", devs)
                                {
                                    modern.show_toast(
                                        format!("Switched audio output to {chosen}"),
                                        now,
                                    );
                                }
                            } else {
                                ui.label(
                                    egui::RichText::new(
                                        "Audio device selector is active in standalone mode.",
                                    )
                                    .color(TEXT_SECONDARY),
                                );
                            }
                            ui.separator();
                            crate::audio::meter_ui::show(ui, audio.meter());
                        }
                        SettingsTab::Midi => {
                            ui.label(
                                egui::RichText::new("MIDI INPUT PORT")
                                    .size(9.0)
                                    .strong()
                                    .color(TEXT_MUTED),
                            );
                            if let Some(ports) = audio.midi_ports() {
                                midi_ports::show(ui, ports);
                            } else {
                                ui.label("Host MIDI active (plugin mode).");
                            }
                            ui.separator();
                            render_panel_menu_items(ui, PanelMenu::Midi, modern, audio);
                        }
                        SettingsTab::System => {
                            ui.label(
                                egui::RichText::new("UI MODE")
                                    .size(9.0)
                                    .strong()
                                    .color(TEXT_MUTED),
                            );
                            ui.checkbox(
                                &mut modern.use_classic_panel,
                                "Use Legacy 1:1 Hardware Panel View",
                            );
                            ui.separator();
                            render_panel_menu_items(ui, PanelMenu::System, modern, audio);
                        }
                        SettingsTab::Sound => {
                            render_panel_menu_items(ui, PanelMenu::Sound, modern, audio);
                        }
                        SettingsTab::Output => {
                            render_panel_menu_items(ui, PanelMenu::Output, modern, audio);
                        }
                        SettingsTab::Pedal => {
                            render_panel_menu_items(ui, PanelMenu::Pedal, modern, audio);
                        }
                        SettingsTab::AuxKb => {
                            render_panel_menu_items(ui, PanelMenu::AuxKb, modern, audio);
                        }
                        SettingsTab::Extern => {
                            render_panel_menu_items(ui, PanelMenu::Extern, modern, audio);
                        }
                        SettingsTab::Organize => {
                            render_panel_menu_items(ui, PanelMenu::Organize, modern, audio);
                        }
                    }
                });
            });
        });
    modern.settings_open = open;
}

/// Renders the Auto-Opening First-Run Quick Setup Wizard (locks backdrop & hides X until
/// Firmware is loaded; provides an intentional "Explore UI without Audio" button).
pub fn render_setup_wizard(
    ctx: &egui::Context,
    modern: &mut ModernUiState,
    audio: &AudioHandle,
    library: &mut BackupLibraryState,
    os_update: &mut OsUpdatePanel,
) {
    if !modern.setup_wizard_open {
        return;
    }
    let fw_ok = os_update.is_loaded();
    let bank_ok = library.archive.is_some();
    if paint_backdrop(ctx, "modern_setup_bg", 210, fw_ok) {
        modern.setup_wizard_open = false;
        return;
    }

    let now = ctx.input(|i| i.time);
    let mut open = modern.setup_wizard_open;
    egui::Window::new("Welcome to ND Matrix 1")
        .id(egui::Id::new("modern_setup_wizard"))
        .title_bar(false)
        .collapsible(false)
        .resizable(false)
        .default_size(Vec2::new(620.0, 380.0))
        .anchor(egui::Align2::CENTER_CENTER, Vec2::ZERO)
        .order(egui::Order::Foreground)
        .show(ctx, |ui| {
            ui.horizontal(|ui| {
                m1_badge(ui, 24.0);
                ui.vertical(|ui| {
                    ui.label(egui::RichText::new("Welcome to ND Matrix 1").size(13.0).strong());
                    ui.label(
                        egui::RichText::new(
                            "One-time setup · Saved automatically for future launches",
                        )
                        .size(9.5)
                        .color(TEXT_MUTED),
                    );
                });
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if fw_ok && ui.button("X").clicked() {
                        open = false;
                    }
                });
            });
            ui.separator();

            // Unified Drag & Drop hint
            egui::Frame::NONE
                .fill(dim_accent(ACCENT_PIANO, 16))
                .stroke(Stroke::new(1.0_f32, dim_accent(ACCENT_PIANO, 110)))
                .corner_radius(CornerRadius::same(7))
                .inner_margin(egui::Margin::symmetric(10, 8))
                .show(ui, |ui| {
                    ui.vertical_centered(|ui| {
                        ui.label(
                            egui::RichText::new(
                                "Drop your Firmware updater (.exe/.dmg/.bin) or .ns4b Bank anywhere on this window",
                            )
                            .size(10.5)
                            .strong()
                            .color(ACCENT_PIANO),
                        );
                        ui.label(
                            egui::RichText::new(
                                "ND Matrix 1 auto-detects each file and remembers it on future launches.",
                            )
                            .size(9.5)
                            .color(TEXT_SECONDARY),
                        );
                    });
                });

            ui.add_space(6.0);

            // Step 1: Firmware (Required)
            step_card(ui, "1", fw_ok, |ui| {
                ui.label(
                    egui::RichText::new(if fw_ok {
                        "1. Firmware / OS Updater  [Loaded]"
                    } else {
                        "1. Load Firmware / OS Updater  [Required]"
                    })
                    .size(11.0)
                    .strong(),
                );
                ui.label(
                    egui::RichText::new(
                        "Required for Organ, Piano, Synth & Effects DSP tables. Extracted locally.",
                    )
                    .size(9.5)
                    .color(TEXT_SECONDARY),
                );
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut modern.firmware_path_input)
                            .hint_text("Paste path or drop OS updater file...")
                            .desired_width(290.0),
                    );
                    #[cfg(feature = "picker")]
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("Select File...")
                                    .strong()
                                    .color(Color32::from_rgb(9, 11, 16)),
                            )
                            .fill(ACCENT_PIANO),
                        )
                        .clicked()
                    {
                        if let Some(p) = pick_firmware_file() {
                            let s = p.display().to_string();
                            modern.firmware_path_input = s.clone();
                            os_update.use_file(&s);
                            modern.show_toast("Firmware file checked", now);
                        }
                    }
                    if ui.button("Load").clicked() {
                        let p = modern.firmware_path_input.clone();
                        os_update.use_file(&p);
                        modern.show_toast("Firmware path checked", now);
                    }
                });
            });

            // Step 2: Sound Bank (.ns4b)
            step_card(ui, "2", bank_ok, |ui| {
                ui.label(
                    egui::RichText::new(if bank_ok {
                        "2. Sound Bank (.ns4b)  [Loaded]"
                    } else {
                        "2. Load Sound Bank (.ns4b)  [Recommended]"
                    })
                    .size(11.0)
                    .strong(),
                );
                ui.label(
                    egui::RichText::new(
                        "Unlocks Piano samples, Sample Synth & Factory Programs.",
                    )
                    .size(9.5)
                    .color(TEXT_SECONDARY),
                );
                ui.horizontal(|ui| {
                    ui.add(
                        egui::TextEdit::singleline(&mut modern.bank_path_input)
                            .hint_text("Paste path or drop .ns4b Sound Bank...")
                            .desired_width(290.0),
                    );
                    #[cfg(feature = "picker")]
                    if ui.button("Select .ns4b...").clicked() {
                        if let Some(p) = pick_bank_file() {
                            modern.bank_path_input = p.display().to_string();
                            match library.open_backup_path(&p) {
                                Ok(()) => modern.show_toast("Sound Bank (.ns4b) loaded!", now),
                                Err(e) => modern.show_toast(format!("Error: {e}"), now),
                            }
                        }
                    }
                    if ui.button("Load").clicked() {
                        let p = modern.bank_path_input.trim().trim_matches('"');
                        match library.open_backup_path(Path::new(p)) {
                            Ok(()) => modern.show_toast("Sound Bank (.ns4b) loaded!", now),
                            Err(e) => modern.show_toast(format!("Error: {e}"), now),
                        }
                    }
                });
            });

            // Step 3: Independent Audio Output Device (#739)
            step_card(ui, "3", true, |ui| {
                ui.label(
                    egui::RichText::new("3. Audio Output Device  [Independent of OS Default]")
                        .size(11.0)
                        .strong(),
                );
                if let Some(devs) = audio.audio_devices() {
                    if let Some(chosen) =
                        audio_devices::show_selector(ui, "wizard_audio_dev", devs)
                    {
                        modern.show_toast(format!("Audio output set to {chosen}"), now);
                    }
                } else {
                    ui.label(
                        egui::RichText::new("Managed by DAW host (plugin mode).")
                            .size(9.5)
                            .color(TEXT_SECONDARY),
                    );
                }
            });

            ui.separator();
            ui.horizontal(|ui| {
                if ui
                    .add(
                        egui::Button::new(
                            egui::RichText::new("Explore UI without Audio")
                                .size(10.0)
                                .color(TEXT_MUTED),
                        )
                        .frame(false),
                    )
                    .clicked()
                {
                    open = false;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add_enabled(
                            fw_ok,
                            egui::Button::new(
                                egui::RichText::new("Start Playing")
                                    .strong()
                                    .color(Color32::from_rgb(9, 11, 16)),
                            )
                            .fill(ACCENT_PIANO),
                        )
                        .clicked()
                    {
                        open = false;
                    }
                });
            });
        });
    modern.setup_wizard_open = open;
}

fn render_panel_menu_items(
    ui: &mut Ui,
    menu: PanelMenu,
    modern: &mut ModernUiState,
    audio: &AudioHandle,
) {
    let pages = panel_menus::pages_of(menu);
    egui::ScrollArea::vertical()
        .max_height(350.0)
        .show(ui, |ui| {
            for page in pages {
                ui.label(
                    egui::RichText::new(format!("{} (p.{})", page.title.to_uppercase(), page.page))
                        .size(8.5)
                        .strong()
                        .color(ACCENT_PIANO),
                );
                for item in page.items {
                    let cur = *modern.menu_values.entry(item.id).or_insert(item.default);
                    let mut next: Option<MenuValue> = None;
                    ui.horizontal(|ui| {
                        ui.label(
                            egui::RichText::new(item.label)
                                .size(10.0)
                                .color(TEXT_SECONDARY),
                        );
                        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                            match item.kind {
                                ItemKind::Toggle => {
                                    let on = matches!(cur, MenuValue::Bool(true));
                                    if chip_button(
                                        ui,
                                        if on { "On" } else { "Off" },
                                        on,
                                        ACCENT_PIANO,
                                    )
                                    .clicked()
                                    {
                                        next = Some(MenuValue::Bool(!on));
                                    }
                                }
                                ItemKind::Enum(choices) => {
                                    let idx = match cur {
                                        MenuValue::Index(i) => {
                                            i.min(choices.len().saturating_sub(1))
                                        }
                                        _ => 0,
                                    };
                                    let shown = choices.get(idx).copied().unwrap_or("");
                                    egui::ComboBox::from_id_salt(("modern_menu", item.id))
                                        .width(150.0)
                                        .selected_text(shown)
                                        .show_ui(ui, |ui| {
                                            for (ci, c) in choices.iter().enumerate() {
                                                if ui.selectable_label(ci == idx, *c).clicked() {
                                                    next = Some(MenuValue::Index(ci));
                                                }
                                            }
                                        });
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
                                    if ui.small_button("Run").clicked() {
                                        next = Some(MenuValue::None);
                                    }
                                }
                            }
                        });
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
                }
                ui.add_space(4.0);
            }
        });
}

fn step_card(ui: &mut Ui, _num: &str, done: bool, body: impl FnOnce(&mut Ui)) {
    let border = if done {
        dim_accent(ACCENT_FX, 120)
    } else {
        BORDER_SUBTLE
    };
    egui::Frame::NONE
        .fill(BG_INSET)
        .stroke(Stroke::new(1.0_f32, border))
        .corner_radius(CornerRadius::same(7))
        .inner_margin(egui::Margin::symmetric(10, 7))
        .show(ui, |ui| {
            ui.set_min_width(ui.available_width());
            body(ui);
        });
    ui.add_space(4.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_overlays_render_cleanly_in_headless_egui() {
        let ctx = egui::Context::default();
        let (audio, _rx) = AudioHandle::new();
        let mut state = Stage4PanelState::default();
        let mut modern = ModernUiState::new(false);
        modern.browser_open = true;
        modern.save_modal_open = true;
        modern.settings_open = true;
        let mut library = BackupLibraryState::new();
        let mut os_update = OsUpdatePanel::new(None, None);
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            render_preset_browser(ctx, &mut state, &mut modern, &audio, &mut library);
            render_save_modal(ctx, &mut state, &mut modern);
            render_settings_drawer(ctx, &mut modern, &audio, &mut library, &mut os_update);
            render_setup_wizard(ctx, &mut modern, &audio, &mut library, &mut os_update);
        });
    }
}
