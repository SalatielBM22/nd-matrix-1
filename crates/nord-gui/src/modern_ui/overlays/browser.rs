//! In-window 4-column Kontakt/Serum-style Preset Browser overlay:
//! Banks | Categories | Presets (with cyan ID badges, vector stars & engine dots) | Inspector.

use super::paint_backdrop;
use crate::audio::{AudioCommand, AudioHandle};
use crate::library::BackupLibraryState;
use crate::modern_ui::state::{BrowserScope, ModernUiState};
use crate::modern_ui::theme::{
    self, dim_accent, ACCENT_FX, ACCENT_GOLD, ACCENT_ORGAN, ACCENT_PIANO, ACCENT_SYNTH, TEXT_MUTED,
};
use crate::modern_ui::widgets::{close_icon_button, star_button};
use crate::panel::Stage4PanelState;
use egui::{Color32, CornerRadius, Stroke, Ui, Vec2};

const BANK_FILTERS: [&str; 10] = [
    "All Banks",
    "User Library",
    "Bank A",
    "Bank B",
    "Bank C",
    "Bank D",
    "Bank E",
    "Bank F",
    "Bank G",
    "Bank H",
];

const CAT_FILTERS: [&str; 7] = [
    "All",
    "Split / Layer",
    "Acoustic Piano",
    "Electric Piano",
    "B3 Organ",
    "Synth Pad",
    "Bass",
];

/// Renders the 4-column In-Window Preset Browser matching the HTML mockup.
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
    let bank_sel_id = egui::Id::new("ndm1_browser_bank_idx");
    let cat_sel_id = egui::Id::new("ndm1_browser_cat_idx");
    let mut bank_idx: usize = ctx.data(|d| d.get_temp(bank_sel_id).unwrap_or(0));
    let mut cat_idx: usize = ctx.data(|d| d.get_temp(cat_sel_id).unwrap_or(0));

    let screen = ctx.screen_rect().size();
    let win_w = (screen.x - 40.0).clamp(540.0, 960.0);
    let win_h = (screen.y - 52.0).clamp(340.0, 520.0);

    egui::Window::new("ND Matrix 1 — Preset Browser")
        .id(egui::Id::new("modern_preset_browser"))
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
            ui.spacing_mut().item_spacing.y = 0.0;

            // 1. Top Header Bar (edge-to-edge, optically centered 26px row)
            egui::Frame::NONE
                .fill(theme::bg_header())
                .corner_radius(CornerRadius {
                    nw: 10,
                    ne: 10,
                    sw: 0,
                    se: 0,
                })
                .inner_margin(egui::Margin::symmetric(12, 9))
                .show(ui, |ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(win_w - 24.0, 26.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                egui::Frame::NONE
                    .fill(theme::bg_inset())
                    .stroke(Stroke::new(1.0_f32, theme::border_subtle()))
                    .corner_radius(CornerRadius::same(6))
                    .inner_margin(egui::Margin::same(2))
                    .show(ui, |ui| {
                        ui.horizontal(|ui| {
                            ui.spacing_mut().item_spacing.x = 2.0;
                            for (lbl, sc) in [
                                ("All Programs", BrowserScope::All),
                                ("Organ", BrowserScope::Organ),
                                ("Piano", BrowserScope::Piano),
                                ("Synth", BrowserScope::Synth),
                            ] {
                                let active = modern.browser_scope == sc;
                                let fill = if active {
                                    theme::bg_surface_3()
                                } else {
                                    Color32::TRANSPARENT
                                };
                                let txt = if active { theme::text_primary() } else { TEXT_MUTED };
                                if ui
                                    .add_sized(
                                        [0.0, 20.0],
                                        egui::Button::new(
                                            egui::RichText::new(lbl)
                                                .size(10.0)
                                                .strong()
                                                .color(txt),
                                        )
                                        .fill(fill)
                                        .stroke(Stroke::NONE)
                                        .corner_radius(CornerRadius::same(4)),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    modern.browser_scope = sc;
                                }
                            }
                        });
                    });

                let search_w = (ui.available_width() - 274.0).max(160.0);
                ui.add(
                    egui::TextEdit::singleline(&mut modern.browser_query)
                        .hint_text("Search presets, engines, or tags...")
                        .margin(egui::Margin::symmetric(10, 6))
                        .desired_width(search_w),
                );

                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if close_icon_button(ui).clicked() {
                        keep_open = false;
                    }
                    #[cfg(feature = "picker")]
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new("Import").size(10.5))
                                .min_size(Vec2::new(54.0, 24.0)),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text("Merge another .ns4b bank or sample pack into the catalog")
                        .clicked()
                    {
                        if let Some(p) = super::pick_bank_file() {
                            let label = p
                                .file_stem()
                                .and_then(|s| s.to_str())
                                .unwrap_or("bank")
                                .to_string();
                            match library.add_backup_path(&p) {
                                Ok(report) => {
                                    let all: Vec<String> = library
                                        .bank_paths()
                                        .into_iter()
                                        .map(|b| b.display().to_string())
                                        .collect();
                                    if let Some(first) = all.first() {
                                        modern.bank_path_input = first.clone();
                                        crate::modern_ui::persist::persist_library_path(
                                            std::path::Path::new(first),
                                        );
                                    }
                                    modern.extra_bank_paths = all.into_iter().skip(1).collect();
                                    modern.show_toast(report.summary(&label), now);
                                }
                                Err(e) => modern.show_toast(format!("Error: {e}"), now),
                            }
                        }
                    }
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new("+ New").size(10.5))
                                .min_size(Vec2::new(50.0, 24.0)),
                        )
                        .clicked()
                    {
                        modern.browser_open = false;
                        modern.save_modal_open = true;
                        modern.save_name = "Init Program".to_string();
                    }
                    let fav_fill = if modern.browser_fav_only {
                        dim_accent(ACCENT_GOLD, 36)
                    } else {
                        theme::bg_surface_2()
                    };
                    let fav_border = if modern.browser_fav_only {
                        ACCENT_GOLD
                    } else {
                        theme::border_subtle()
                    };
                    if ui
                        .add(
                            egui::Button::new(
                                egui::RichText::new("Favorites")
                                    .size(10.5)
                                    .color(if modern.browser_fav_only {
                                        ACCENT_GOLD
                                    } else {
                                        theme::text_secondary()
                                    }),
                            )
                            .fill(fav_fill)
                            .stroke(Stroke::new(1.0_f32, fav_border))
                            .min_size(Vec2::new(72.0, 24.0)),
                        )
                        .clicked()
                    {
                        modern.browser_fav_only = !modern.browser_fav_only;
                    }
                });
                    },
                    );
                });

            // Edge-to-edge hairline below header
            let top_sep = ui
                .allocate_exact_size(Vec2::new(win_w, 1.0), egui::Sense::hover())
                .0;
            ui.painter().rect_filled(top_sep, 0.0, theme::border_subtle());

            // 2. 4-Column Body: BANKS | CATEGORIES | PRESETS | INSPECTOR
            let query = modern.browser_query.trim().to_ascii_lowercase();
            let mut load_program: Option<String> = None;
            let mut load_piano: Option<String> = None;
            let mut load_sample: Option<String> = None;
            let mut load_user_idx: Option<usize> = None;
            let mut toggle_fav_key: Option<String> = None;
            let mut select_key: Option<String> = None;

            let body_h = (win_h - 106.0).max(200.0);
            let total_w = win_w - 24.0;
            let col1_w = (total_w * 0.155).clamp(108.0, 140.0);
            let col2_w = (total_w * 0.155).clamp(108.0, 140.0);
            let col4_w = (total_w * 0.235).clamp(172.0, 216.0);
            let col3_w = (total_w - col1_w - col2_w - col4_w - 64.0).max(160.0);

            let total_count = modern.user_presets.len() + library.programs.len();

            egui::Frame::NONE
                .inner_margin(egui::Margin::symmetric(12, 8))
                .show(ui, |ui| {
                    ui.spacing_mut().item_spacing.y = 4.0;
                    ui.horizontal_top(|ui| {
                // Col 1: BANKS
                ui.allocate_ui_with_layout(
                    Vec2::new(col1_w, body_h),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        col_heading(ui, "BANKS", None);
                        for (i, b) in BANK_FILTERS.iter().enumerate() {
                            let cnt = match i {
                                0 => total_count,
                                1 => modern.user_presets.len(),
                                _ => {
                                    library
                                        .programs
                                        .iter()
                                        .filter(|p| matches_bank_filter(p, b))
                                        .count()
                                }
                            };
                            if filter_row(ui, b, Some(cnt), bank_idx == i) {
                                bank_idx = i;
                            }
                        }
                    },
                );
                ui.separator();

                // Col 2: CATEGORIES
                ui.allocate_ui_with_layout(
                    Vec2::new(col2_w, body_h),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        col_heading(ui, "CATEGORIES", None);
                        for (i, c) in CAT_FILTERS.iter().enumerate() {
                            let cnt = if i == 0 { Some(total_count) } else { None };
                            if filter_row(ui, c, cnt, cat_idx == i) {
                                cat_idx = i;
                            }
                        }
                    },
                );
                ui.separator();

                // Col 3: PRESETS
                ui.allocate_ui_with_layout(
                    Vec2::new(col3_w, body_h),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        col_heading(ui, "PRESETS", Some(total_count));
                        egui::ScrollArea::vertical()
                            .id_salt("ndm1_browser_presets_scroll")
                            .auto_shrink([false, false])
                            .max_height(body_h - 24.0)
                            .show(ui, |ui| {
                                let mut shown = 0usize;

                                // User Presets
                                if bank_idx == 0 || bank_idx == 1 {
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
                                        shown += 1;
                                        let sel =
                                            modern.browser_selected.as_deref() == Some(&up.id);
                                        let (fav_hit, clicked, dbl) =
                                            preset_row(ui, &up.id, &up.name, is_fav, sel);
                                        if fav_hit {
                                            toggle_fav_key = Some(up.id.clone());
                                        }
                                        if clicked {
                                            select_key = Some(up.id.clone());
                                            load_user_idx = Some(idx);
                                        }
                                        if dbl && !modern.browser_keep_open {
                                            keep_open = false;
                                        }
                                    }
                                }

                                // Archive Programs
                                if bank_idx != 1
                                    && matches!(
                                        modern.browser_scope,
                                        BrowserScope::All | BrowserScope::Organ
                                    )
                                {
                                    for entry in &library.programs {
                                        if bank_idx >= 2
                                            && !matches_bank_filter(entry, BANK_FILTERS[bank_idx])
                                        {
                                            continue;
                                        }
                                        let slot_info = library.program_slot_label(entry);
                                        let (fallback_badge, clean_title) =
                                            parse_program_entry(entry);
                                        let badge = slot_info
                                            .as_ref()
                                            .map(|(hw, _)| hw.as_str())
                                            .unwrap_or(fallback_badge);
                                        if !query.is_empty()
                                            && !matches_program_query(
                                                entry,
                                                clean_title,
                                                slot_info.as_ref(),
                                                &query,
                                            )
                                        {
                                            continue;
                                        }
                                        let is_fav = modern.favorites.contains(entry);
                                        if modern.browser_fav_only && !is_fav {
                                            continue;
                                        }
                                        shown += 1;
                                        let sel =
                                            modern.browser_selected.as_deref() == Some(entry.as_str());
                                        let (fav_hit, clicked, dbl) =
                                            preset_row(ui, badge, clean_title, is_fav, sel);
                                        if fav_hit {
                                            toggle_fav_key = Some(entry.clone());
                                        }
                                        if clicked {
                                            select_key = Some(entry.clone());
                                            load_program = Some(entry.clone());
                                        }
                                        if dbl && !modern.browser_keep_open {
                                            keep_open = false;
                                        }
                                    }
                                }

                                // Piano / Synth Samples when scoped
                                if modern.browser_scope == BrowserScope::Piano {
                                    for entry in &library.pianos {
                                        if !query.is_empty()
                                            && !entry.to_ascii_lowercase().contains(&query)
                                        {
                                            continue;
                                        }
                                        shown += 1;
                                        let sel =
                                            modern.browser_selected.as_deref() == Some(entry.as_str());
                                        let (_, clicked, dbl) =
                                            preset_row(ui, "PNO", entry, false, sel);
                                        if clicked {
                                            select_key = Some(entry.clone());
                                            load_piano = Some(entry.clone());
                                        }
                                        if dbl && !modern.browser_keep_open {
                                            keep_open = false;
                                        }
                                    }
                                } else if modern.browser_scope == BrowserScope::Synth {
                                    for entry in &library.samples {
                                        if !query.is_empty()
                                            && !entry.to_ascii_lowercase().contains(&query)
                                        {
                                            continue;
                                        }
                                        shown += 1;
                                        let sel =
                                            modern.browser_selected.as_deref() == Some(entry.as_str());
                                        let (_, clicked, dbl) =
                                            preset_row(ui, "SYN", entry, false, sel);
                                        if clicked {
                                            select_key = Some(entry.clone());
                                            load_sample = Some(entry.clone());
                                        }
                                        if dbl && !modern.browser_keep_open {
                                            keep_open = false;
                                        }
                                    }
                                }

                                if shown == 0 {
                                    ui.add_space(90.0);
                                    ui.vertical_centered(|ui| {
                                        ui.label(
                                            egui::RichText::new("No .ns4b Sound Bank Loaded")
                                                .size(13.0)
                                                .strong()
                                                .color(theme::text_primary()),
                                        );
                                        ui.add_space(4.0);
                                        ui.label(
                                            egui::RichText::new(
                                                "Load a .ns4b backup in Quick Setup to browse Factory Programs & Samples,\nor click + New to save your own User Presets.",
                                            )
                                            .size(10.5)
                                            .color(theme::text_secondary()),
                                        );
                                        ui.add_space(10.0);
                                        if ui
                                            .add(
                                                egui::Button::new(
                                                    egui::RichText::new("Open Quick Setup")
                                                        .size(11.0)
                                                        .strong()
                                                        .color(Color32::from_rgb(9, 11, 16)),
                                                )
                                                .fill(ACCENT_PIANO)
                                                .min_size(Vec2::new(130.0, 26.0)),
                                            )
                                            .clicked()
                                        {
                                            keep_open = false;
                                            modern.setup_wizard_open = true;
                                        }
                                    });
                                }
                            });
                    },
                );
                ui.separator();

                // Col 4: INSPECTOR
                ui.allocate_ui_with_layout(
                    Vec2::new(col4_w, body_h),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        col_heading(ui, "INSPECTOR", None);
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "{} · {}",
                                state.prog_id,
                                BANK_FILTERS[bank_idx]
                            ))
                            .size(9.5)
                            .monospace()
                            .color(ACCENT_PIANO),
                        );
                        ui.label(
                            egui::RichText::new(&state.prog_title)
                                .size(13.5)
                                .strong()
                                .color(theme::text_primary()),
                        );
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new("Active program voice routing and live parameters.")
                                .size(10.0)
                                .color(theme::text_secondary()),
                        );
                        ui.add_space(8.0);
                        ui.separator();
                        ui.add_space(6.0);
                        let pno_name = state
                            .loaded_piano_name
                            .as_deref()
                            .unwrap_or("No Piano Loaded");
                        let syn_name = state
                            .loaded_sample_name
                            .as_deref()
                            .unwrap_or("Analog Warm Saw");
                        inspector_kv(ui, "Organ", format!("{:?}", state.organ_model), ACCENT_ORGAN);
                        inspector_kv(ui, "Piano", pno_name.to_string(), ACCENT_PIANO);
                        inspector_kv(ui, "Synth", syn_name.to_string(), ACCENT_SYNTH);
                        inspector_kv(ui, "Tempo", format!("{:.0} BPM", modern.bpm), theme::text_primary());
                        ui.add_space(12.0);
                        if ui
                            .add_sized(
                                [ui.available_width(), 26.0],
                                egui::Button::new("Duplicate as User Preset"),
                            )
                            .clicked()
                        {
                            modern.save_modal_open = true;
                            modern.save_name = format!("{} Copy", state.prog_title);
                            keep_open = false;
                        }
                    },
                );
            });
                });

            // Apply interactions
            if let Some(k) = toggle_fav_key {
                modern.toggle_favorite(&k);
            }
            if let Some(k) = select_key {
                modern.browser_selected = Some(k);
            }
            if let Some(idx) = load_user_idx {
                if let Some(up) = modern.user_presets.get(idx).cloned() {
                    state.prog_id = up.id;
                    state.prog_title = up.name.clone();
                    state.organ_drawbars = up.drawbars;
                    state.synth_cutoff = up.synth_cutoff;
                    state.synth_resonance = up.synth_res;
                    audio.send_command(AudioCommand::SetDrawbars(up.drawbars));
                    audio.send_command(AudioCommand::SetSynthCutoff(up.synth_cutoff));
                    audio.send_command(AudioCommand::SetSynthResonance(up.synth_res));
                    modern.dirty = false;
                    modern.show_toast(format!("Loaded {}", up.name), now);
                }
            }
            if let Some(entry) = load_program {
                library.load_program_entry(&entry, state, audio);
                modern.last_program_entry = Some(entry.clone());
                modern.show_toast(format!("Loaded {}", parse_program_entry(&entry).1), now);
            }
            if let Some(entry) = load_piano {
                library.request_piano_entry(&entry);
                modern.show_toast(format!("Loading {entry}..."), now);
            }
            if let Some(entry) = load_sample {
                library.request_sample_entry(&entry);
                modern.show_toast(format!("Loading {entry}..."), now);
            }

            // 3. Footer Bar (edge-to-edge hairline + optically centered 26px row)
            let bot_sep = ui
                .allocate_exact_size(Vec2::new(win_w, 1.0), egui::Sense::hover())
                .0;
            ui.painter().rect_filled(bot_sep, 0.0, theme::border_subtle());
            egui::Frame::NONE
                .fill(theme::bg_header())
                .corner_radius(CornerRadius {
                    nw: 0,
                    ne: 0,
                    sw: 10,
                    se: 10,
                })
                .inner_margin(egui::Margin::symmetric(14, 9))
                .show(ui, |ui| {
                    ui.allocate_ui_with_layout(
                        Vec2::new(win_w - 28.0, 26.0),
                        egui::Layout::left_to_right(egui::Align::Center),
                        |ui| {
                            ui.label(
                                egui::RichText::new(
                                    "Click to audition · Double-click to load & close · Esc to close",
                                )
                                .size(10.0)
                                .color(TEXT_MUTED),
                            );
                            ui.with_layout(
                                egui::Layout::right_to_left(egui::Align::Center),
                                |ui| {
                                    if ui
                                        .add_sized(
                                            [102.0, 26.0],
                                            egui::Button::new(
                                                egui::RichText::new("Load & Close")
                                                    .size(11.0)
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
                                        keep_open = false;
                                    }
                                    ui.add_space(6.0);
                                    ui.checkbox(&mut modern.browser_keep_open, "Keep open");
                                },
                            );
                        },
                    );
                });
        });

    ctx.data_mut(|d| {
        d.insert_temp(bank_sel_id, bank_idx);
        d.insert_temp(cat_sel_id, cat_idx);
    });
    modern.browser_open = keep_open;
}

fn matches_program_query(
    entry: &str,
    clean_title: &str,
    slot_info: Option<&(String, String)>,
    query_lower: &str,
) -> bool {
    if entry.to_ascii_lowercase().contains(query_lower)
        || clean_title.to_ascii_lowercase().contains(query_lower)
    {
        return true;
    }
    if let Some((hw, num)) = slot_info {
        let hw_low = hw.to_ascii_lowercase();
        let hw_nocolon = hw_low.replace(':', "");
        if hw_low.contains(query_lower)
            || hw_nocolon.contains(query_lower)
            || num.contains(query_lower)
        {
            return true;
        }
    }
    false
}

fn matches_bank_filter(entry: &str, bank_label: &str) -> bool {
    let letter = bank_label.strip_prefix("Bank ").unwrap_or(bank_label);
    entry.contains(&format!("Bank {letter}/")) || entry.starts_with(&format!("{letter}:"))
}

fn parse_program_entry(entry: &str) -> (&str, &str) {
    let file = entry.rsplit('/').next().unwrap_or(entry);
    let title = file.strip_suffix(".ns4p").unwrap_or(file);
    let badge = entry
        .split('/')
        .find(|seg| seg.starts_with("Bank "))
        .and_then(|seg| seg.strip_prefix("Bank "))
        .unwrap_or("PGM");
    (badge, title)
}

fn col_heading(ui: &mut Ui, title: &str, count: Option<usize>) {
    ui.horizontal(|ui| {
        ui.label(
            egui::RichText::new(title)
                .size(9.0)
                .strong()
                .color(TEXT_MUTED),
        );
        if let Some(c) = count {
            ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                ui.label(
                    egui::RichText::new(format!("{c}"))
                        .size(9.0)
                        .monospace()
                        .color(TEXT_MUTED),
                );
            });
        }
    });
    ui.add_space(4.0);
}

fn filter_row(ui: &mut Ui, label: &str, count: Option<usize>, active: bool) -> bool {
    let w = ui.available_width();
    let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), egui::Sense::click());
    let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
    let p = ui.painter();
    let fill = if active {
        dim_accent(ACCENT_PIANO, 38)
    } else if resp.hovered() {
        theme::bg_surface_2()
    } else {
        Color32::TRANSPARENT
    };
    if fill != Color32::TRANSPARENT {
        p.rect_filled(rect, CornerRadius::same(5), fill);
    }
    p.text(
        egui::Pos2::new(rect.left() + 8.0, rect.center().y),
        egui::Align2::LEFT_CENTER,
        label,
        egui::FontId::proportional(10.5),
        if active {
            ACCENT_PIANO
        } else {
            theme::text_secondary()
        },
    );
    if let Some(c) = count {
        p.text(
            egui::Pos2::new(rect.right() - 8.0, rect.center().y),
            egui::Align2::RIGHT_CENTER,
            format!("{c}"),
            egui::FontId::monospace(9.5),
            if active { ACCENT_PIANO } else { TEXT_MUTED },
        );
    }
    resp.clicked()
}

fn preset_row(
    ui: &mut Ui,
    badge: &str,
    title: &str,
    is_fav: bool,
    selected: bool,
) -> (bool, bool, bool) {
    let mut fav_clicked = false;
    let mut row_clicked = false;
    let mut row_dbl = false;
    ui.horizontal(|ui| {
        if star_button(ui, is_fav).clicked() {
            fav_clicked = true;
        }
        let w = ui.available_width().max(120.0);
        let (rect, resp) = ui.allocate_exact_size(Vec2::new(w, 24.0), egui::Sense::click());
        let resp = resp.on_hover_cursor(egui::CursorIcon::PointingHand);
        let p = ui.painter();
        let fill = if selected {
            dim_accent(ACCENT_PIANO, 34)
        } else if resp.hovered() {
            theme::bg_surface_2()
        } else {
            Color32::TRANSPARENT
        };
        if fill != Color32::TRANSPARENT {
            p.rect_filled(rect, CornerRadius::same(5), fill);
        }
        if selected {
            p.rect_stroke(
                rect,
                CornerRadius::same(5),
                Stroke::new(1.0_f32, dim_accent(ACCENT_PIANO, 120)),
                egui::StrokeKind::Inside,
            );
        }
        let b_rect =
            egui::Rect::from_min_size(rect.min + Vec2::new(4.0, 4.0), Vec2::new(38.0, 16.0));
        p.rect_filled(b_rect, CornerRadius::same(3), dim_accent(ACCENT_PIANO, 30));
        p.text(
            b_rect.center(),
            egui::Align2::CENTER_CENTER,
            badge,
            egui::FontId::monospace(9.5),
            ACCENT_PIANO,
        );
        p.text(
            egui::Pos2::new(b_rect.right() + 8.0, rect.center().y),
            egui::Align2::LEFT_CENTER,
            title,
            egui::FontId::proportional(11.0),
            theme::text_primary(),
        );
        // 4 colored engine indicator dots on right (Amber / Sky / Violet / Emerald)
        let cols = [ACCENT_ORGAN, ACCENT_PIANO, ACCENT_SYNTH, ACCENT_FX];
        for (i, col) in cols.iter().enumerate() {
            let cx = rect.right() - 34.0 + (i as f32) * 8.0;
            p.circle_filled(egui::Pos2::new(cx, rect.center().y), 2.5, *col);
        }
        row_clicked = resp.clicked();
        row_dbl = resp.double_clicked();
    });
    (fav_clicked, row_clicked, row_dbl)
}

fn inspector_kv(ui: &mut Ui, key: &str, val: String, val_color: Color32) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(key).size(10.0).color(TEXT_MUTED));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.label(
                egui::RichText::new(val)
                    .size(10.5)
                    .strong()
                    .color(val_color),
            );
        });
    });
    ui.add_space(2.0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn slot_search_matches_hardware_and_numeric_codes() {
        // Bank A (0), Page 3 (2*8=16), Slot 7 (+6) => flat 22 => ("A:37", "137")
        let slot = BackupLibraryState::format_program_slot(22);
        assert_eq!(slot, ("A:37".to_string(), "137".to_string()));
        assert!(matches_program_query(
            "Program/Bank A/Fast Strings.ns4p",
            "Fast Strings",
            Some(&slot),
            "a:37"
        ));
        assert!(matches_program_query(
            "Program/Bank A/Fast Strings.ns4p",
            "Fast Strings",
            Some(&slot),
            "137"
        ));
        assert!(matches_program_query(
            "Program/Bank A/Fast Strings.ns4p",
            "Fast Strings",
            Some(&slot),
            "a37"
        ));
        assert!(!matches_program_query(
            "Program/Bank A/Fast Strings.ns4p",
            "Fast Strings",
            Some(&slot),
            "b:12"
        ));
    }

    #[test]
    fn preset_browser_renders_cleanly() {
        let ctx = egui::Context::default();
        let (audio, _rx) = AudioHandle::new();
        let mut state = Stage4PanelState::default();
        let mut modern = ModernUiState::new(true);
        modern.browser_open = true;
        let mut library = BackupLibraryState::new();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            render_preset_browser(ctx, &mut state, &mut modern, &audio, &mut library);
        });
    }
}
