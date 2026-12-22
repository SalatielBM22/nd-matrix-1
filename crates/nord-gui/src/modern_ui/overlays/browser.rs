//! In-window 4-column Kontakt/Serum-style Preset Browser overlay:
//! Banks | Categories | Presets (with cyan ID badges, vector stars & engine dots) | Inspector.

use super::inspector_layers;
use super::paint_backdrop;
use crate::audio::{AudioCommand, AudioHandle, OrganEdit};
use crate::library::BackupLibraryState;
use crate::modern_ui::state::{BrowserScope, ModernUiState, PickTarget};
use crate::modern_ui::theme::{
    self, dim_accent, ACCENT_FX, ACCENT_GOLD, ACCENT_ORGAN, ACCENT_PIANO, ACCENT_SYNTH,
    ACCENT_WARN, TEXT_MUTED,
};
use crate::modern_ui::widgets::{close_icon_button, star_button};
use crate::modern_ui::zones::Section;
use crate::panel::Stage4PanelState;
use egui::{Color32, CornerRadius, Stroke, Ui, Vec2};
use nord_core::cbin::PresetSection;
use nord_core::organ::OrganModel;
use nord_core::piano::PianoCategory;
use std::collections::BTreeMap;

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

const ORGAN_MODELS: [(&str, &str, OrganModel, bool, &str); 6] = [
    ("org:b3", "B3 Classic", OrganModel::B3, false, "B3"),
    ("org:b3_bass", "B3 Bass", OrganModel::B3, true, "B3"),
    ("org:vox", "Vox Continental", OrganModel::Vox, false, "Vox"),
    (
        "org:farfisa",
        "Farfisa Compact",
        OrganModel::Farfisa,
        false,
        "Farfisa",
    ),
    (
        "org:pipe1",
        "Pipe Organ 1",
        OrganModel::Pipe1,
        false,
        "Pipe",
    ),
    (
        "org:pipe2",
        "Pipe Organ 2",
        OrganModel::Pipe2,
        false,
        "Pipe",
    ),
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
    let cat_sel_id = egui::Id::new("ndm1_browser_cat_key");
    let last_scope_id = egui::Id::new("ndm1_browser_last_scope");
    let prev_scope: BrowserScope =
        ctx.data(|d| d.get_temp(last_scope_id).unwrap_or(modern.browser_scope));
    let mut bank_idx: usize = ctx.data(|d| d.get_temp(bank_sel_id).unwrap_or(0));
    let mut selected_cat: Option<String> = ctx.data(|d| d.get_temp(cat_sel_id).unwrap_or(None));
    if prev_scope != modern.browser_scope {
        bank_idx = 0;
        selected_cat = None;
    }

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
                                    && modern.browser_scope != sc
                                {
                                    modern.browser_scope = sc;
                                    bank_idx = 0;
                                    selected_cat = None;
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
                        .add_enabled(
                            !modern.is_file_pick_open(),
                            egui::Button::new(
                                egui::RichText::new(if modern.is_file_pick_open() {
                                    "Opening..."
                                } else {
                                    "Import"
                                })
                                .size(10.5),
                            )
                            .min_size(Vec2::new(54.0, 24.0)),
                        )
                        .on_hover_cursor(egui::CursorIcon::PointingHand)
                        .on_hover_text("Merge another .ns4b bank or sample pack into the catalog")
                        .clicked()
                    {
                        modern.start_file_pick(PickTarget::MergeBank);
                    }
                    if ui
                        .add(
                            egui::Button::new(egui::RichText::new("+ New").size(10.5))
                                .min_size(Vec2::new(50.0, 24.0)),
                        )
                        .clicked()
                    {
                        modern.browser_open = false;
                        modern.open_save_modal_new("Init Program");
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
            let mut load_organ_model: Option<(OrganModel, bool, &'static str)> = None;
            let mut load_section_preset: Option<(PresetSection, String, bool)> = None;
            let mut toggle_fav_key: Option<String> = None;
            let mut select_key: Option<String> = None;
            let mut edit_user_id: Option<String> = None;
            let mut overwrite_user_id: Option<String> = None;
            let mut delete_user_id: Option<String> = None;

            let body_h = (win_h - 106.0).max(200.0);
            let total_w = win_w - 24.0;
            let col1_w = (total_w * 0.155).clamp(108.0, 140.0);
            let col2_w = (total_w * 0.155).clamp(108.0, 140.0);
            let col4_w = (total_w * 0.235).clamp(172.0, 216.0);
            let col3_w = (total_w - col1_w - col2_w - col4_w - 64.0).max(160.0);

            let bank_filters = build_bank_filters(modern.browser_scope, state, modern, library);
            let cat_filters = build_cat_filters(modern.browser_scope, state, modern, library);
            if bank_idx >= bank_filters.len() {
                bank_idx = 0;
            }
            if selected_cat
                .as_ref()
                .is_some_and(|k| !cat_filters.iter().any(|c| c.key.as_ref() == Some(k)))
            {
                selected_cat = None;
            }
            let items = collect_browser_items(
                modern.browser_scope,
                bank_idx,
                selected_cat.as_deref(),
                &query,
                modern.browser_fav_only,
                state,
                modern,
                library,
            );
            let active_bank_label = bank_filters
                .get(bank_idx)
                .map(|(lbl, _)| lbl.clone())
                .unwrap_or_else(|| "All".to_string());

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
                        egui::ScrollArea::vertical()
                            .id_salt("ndm1_browser_banks_scroll")
                            .auto_shrink([false, false])
                            .max_height(body_h - 24.0)
                            .show(ui, |ui| {
                                for (i, (b, cnt)) in bank_filters.iter().enumerate() {
                                    if filter_row(ui, b, Some(*cnt), bank_idx == i) {
                                        bank_idx = i;
                                    }
                                }
                            });
                    },
                );
                ui.separator();

                // Col 2: CATEGORIES
                ui.allocate_ui_with_layout(
                    Vec2::new(col2_w, body_h),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        col_heading(ui, "CATEGORIES", None);
                        egui::ScrollArea::vertical()
                            .id_salt("ndm1_browser_cats_scroll")
                            .auto_shrink([false, false])
                            .max_height(body_h - 24.0)
                            .show(ui, |ui| {
                                for c in &cat_filters {
                                    if filter_row(ui, &c.label, c.count, selected_cat == c.key) {
                                        selected_cat = c.key.clone();
                                    }
                                }
                            });
                    },
                );
                ui.separator();

                // Col 3: PRESETS
                ui.allocate_ui_with_layout(
                    Vec2::new(col3_w, body_h),
                    egui::Layout::top_down(egui::Align::LEFT),
                    |ui| {
                        col_heading(ui, "PRESETS", Some(items.len()));
                        egui::ScrollArea::vertical()
                            .id_salt("ndm1_browser_presets_scroll")
                            .auto_shrink([false, false])
                            .max_height(body_h - 24.0)
                            .show(ui, |ui| {
                                for item in &items {
                                    let is_fav = modern.favorites.contains(item.fav_key());
                                    let sel =
                                        modern.browser_selected.as_deref() == Some(item.fav_key());
                                    let (fav_hit, clicked, dbl, row_resp) = preset_row(
                                        ui,
                                        item.badge(),
                                        item.title(),
                                        item.hover_text(),
                                        is_fav,
                                        sel,
                                    );
                                    if let BrowserItem::UserPreset { id, .. } = item {
                                        let uid = id.clone();
                                        row_resp.context_menu(|ui| {
                                            if ui.button("Edit / Overwrite...").clicked() {
                                                edit_user_id = Some(uid.clone());
                                                ui.close_menu();
                                            }
                                            if ui.button("Overwrite with Current").clicked() {
                                                overwrite_user_id = Some(uid.clone());
                                                ui.close_menu();
                                            }
                                            ui.separator();
                                            if ui.button("Delete Preset").clicked() {
                                                delete_user_id = Some(uid.clone());
                                                ui.close_menu();
                                            }
                                        });
                                    }
                                    if fav_hit {
                                        toggle_fav_key = Some(item.fav_key().to_string());
                                    }
                                    if clicked {
                                        match item {
                                            BrowserItem::UserPreset { idx, .. } => {
                                                select_key = Some(item.fav_key().to_string());
                                                load_user_idx = Some(*idx);
                                            }
                                            BrowserItem::Program { entry, .. } => {
                                                select_key = Some(item.fav_key().to_string());
                                                load_program = Some(entry.clone());
                                            }
                                            BrowserItem::OrganModel {
                                                model,
                                                b3_bass,
                                                title,
                                                ..
                                            } => {
                                                select_key = Some(item.fav_key().to_string());
                                                load_organ_model =
                                                    Some((*model, *b3_bass, *title));
                                            }
                                            BrowserItem::SectionPreset {
                                                section, entry, ..
                                            } => {
                                                load_section_preset =
                                                    Some((*section, entry.clone(), dbl));
                                            }
                                            BrowserItem::PianoSample { entry, .. } => {
                                                select_key = Some(item.fav_key().to_string());
                                                load_piano = Some(entry.clone());
                                            }
                                            BrowserItem::SynthSample { entry, .. } => {
                                                select_key = Some(item.fav_key().to_string());
                                                load_sample = Some(entry.clone());
                                            }
                                        }
                                    }
                                    if dbl
                                        && !modern.browser_keep_open
                                        && !matches!(item, BrowserItem::SectionPreset { .. })
                                    {
                                        keep_open = false;
                                    }
                                }

                                if items.is_empty() {
                                    ui.add_space(90.0);
                                    ui.vertical_centered(|ui| {
                                        let empty_title = if library.archive.is_none()
                                            && modern.browser_scope != BrowserScope::Organ
                                        {
                                            "No .ns4b Sound Bank Loaded"
                                        } else {
                                            "No Matching Presets"
                                        };
                                        ui.label(
                                            egui::RichText::new(empty_title)
                                                .size(13.0)
                                                .strong()
                                                .color(theme::text_primary()),
                                        );
                                        ui.add_space(4.0);
                                        let empty_sub = if library.archive.is_none()
                                            && modern.browser_scope != BrowserScope::Organ
                                        {
                                            "Load a .ns4b backup in Quick Setup to browse Factory Programs & Samples,\nor click + New to save your own User Presets."
                                        } else {
                                            "Try clearing the search query, category filter, or Favorites filter."
                                        };
                                        ui.label(
                                            egui::RichText::new(empty_sub)
                                                .size(10.5)
                                                .color(theme::text_secondary()),
                                        );
                                        if library.archive.is_none()
                                            && modern.browser_scope != BrowserScope::Organ
                                        {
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
                        // Seven layer rows do not fit a short window: the column scrolls.
                        egui::ScrollArea::vertical()
                            .id_salt("ndm1_browser_inspector")
                            .max_height(body_h)
                            .show(ui, |ui| {
                        col_heading(ui, "INSPECTOR", None);
                        ui.add_space(4.0);
                        ui.label(
                            egui::RichText::new(format!(
                                "{} · {}",
                                state.prog_id, active_bank_label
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
                        for row in inspector_layers::rows(state, modern) {
                            let color = match row.section {
                                _ if !row.on => TEXT_MUTED,
                                Section::Organ => ACCENT_ORGAN,
                                Section::Piano => ACCENT_PIANO,
                                Section::Synth => ACCENT_SYNTH,
                            };
                            inspector_kv(ui, &row.label(), row.sound.clone(), color);
                        }
                        inspector_kv(ui, "Tempo", format!("{:.0} BPM", modern.bpm), theme::text_primary());
                        let selected_user = modern.find_user_preset(&state.prog_id).cloned();
                        if let Some(up) = &selected_user {
                            inspector_kv(ui, "Category", up.category.clone(), theme::text_primary());
                            if !up.notes.is_empty() {
                                ui.add_space(4.0);
                                ui.label(
                                    egui::RichText::new(&up.notes)
                                        .size(9.5)
                                        .color(TEXT_MUTED),
                                );
                            }
                        }
                        ui.add_space(12.0);
                        if ui
                            .add_sized(
                                [ui.available_width(), 26.0],
                                egui::Button::new("Duplicate as User Preset"),
                            )
                            .clicked()
                        {
                            modern.open_save_modal_new(format!("{} Copy", state.prog_title));
                            keep_open = false;
                        }
                        if let Some(up) = selected_user {
                            ui.add_space(6.0);
                            let confirm_del_id = egui::Id::new("ndm1_browser_confirm_del");
                            let pending_del: Option<String> =
                                ctx.data(|d| d.get_temp(confirm_del_id).unwrap_or(None));
                            let confirming = pending_del.as_deref() == Some(up.id.as_str());
                            let btn_w = ((ui.available_width() - 6.0) * 0.5).max(60.0);
                            ui.horizontal(|ui| {
                                ui.spacing_mut().item_spacing.x = 6.0;
                                if ui
                                    .add_sized([btn_w, 26.0], egui::Button::new("Edit / Overwrite"))
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    edit_user_id = Some(up.id.clone());
                                    ctx.data_mut(|d| {
                                        d.insert_temp::<Option<String>>(confirm_del_id, None);
                                    });
                                }
                                let del_label = if confirming { "Confirm?" } else { "Delete" };
                                if ui
                                    .add_sized(
                                        [btn_w, 26.0],
                                        egui::Button::new(
                                            egui::RichText::new(del_label)
                                                .size(10.5)
                                                .color(ACCENT_WARN),
                                        )
                                        .fill(dim_accent(
                                            ACCENT_WARN,
                                            if confirming { 46 } else { 20 },
                                        ))
                                        .stroke(Stroke::new(
                                            1.0_f32,
                                            dim_accent(ACCENT_WARN, if confirming { 180 } else { 90 }),
                                        )),
                                    )
                                    .on_hover_cursor(egui::CursorIcon::PointingHand)
                                    .clicked()
                                {
                                    if confirming {
                                        delete_user_id = Some(up.id.clone());
                                        ctx.data_mut(|d| {
                                            d.insert_temp::<Option<String>>(confirm_del_id, None);
                                        });
                                    } else {
                                        ctx.data_mut(|d| {
                                            d.insert_temp(confirm_del_id, Some(up.id.clone()));
                                        });
                                    }
                                }
                            });
                        }
                            });
                    },
                );
            });
                });

            // Apply interactions
            if let Some(id) = edit_user_id {
                modern.open_save_modal_for_target(&id, &state.prog_title, state.prog_id == id);
                keep_open = false;
            }
            if let Some(id) = overwrite_user_id {
                if let Some(name) = modern.overwrite_user_preset_sound(
                    &id,
                    state.organ_drawbars,
                    state.synth_cutoff,
                    state.synth_resonance,
                ) {
                    state.prog_id = id.clone();
                    state.prog_title = name.clone();
                    modern.show_toast(format!("Overwrote {id} · {name}"), now);
                }
            }
            if let Some(id) = delete_user_id {
                if let Some(removed) = modern.remove_user_preset(&id) {
                    if state.prog_id == id {
                        state.prog_id = "NEW".to_string();
                        modern.dirty = true;
                    }
                    modern.show_toast(
                        format!("Deleted {} · {}", removed.id, removed.name),
                        now,
                    );
                }
            }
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
                crate::modern_ui::layer_ops::sync_load_targets(&modern.kb, library);
                library.request_piano_entry(&entry);
                modern.show_toast(format!("Loading {}...", clean_sample_title(&entry, ".npno")), now);
            }
            if let Some(entry) = load_sample {
                crate::modern_ui::layer_ops::sync_load_targets(&modern.kb, library);
                library.request_sample_entry(&entry);
                modern.show_toast(format!("Loading {}...", clean_sample_title(&entry, ".nsmp4")), now);
            }
            if let Some((model, b3_bass, title)) = load_organ_model {
                state.organ_model = model;
                state.organ_ui.b3_bass = b3_bass;
                modern.organ_view_b.model = model;
                modern.organ_view_b.b3_bass = b3_bass;
                audio.send_command(AudioCommand::Organ(OrganEdit::Model { model, b3_bass }));
                modern.dirty = true;
                modern.show_toast(format!("Selected {title}"), now);
            }
            if let Some((section, entry, dbl)) = load_section_preset {
                library.load_preset_entry(section, &entry, None, state, audio);
                if let Some(err) = &library.error_message {
                    modern.show_toast(err.clone(), now);
                } else {
                    modern.browser_selected = Some(entry.clone());
                    state.program_ui.library.presets.mark_loaded(section, &entry);
                    modern.show_toast(format!("Loaded {}", clean_preset_title(&entry)), now);
                    if dbl && !modern.browser_keep_open {
                        keep_open = false;
                    }
                }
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
        d.insert_temp(cat_sel_id, selected_cat);
        d.insert_temp(last_scope_id, modern.browser_scope);
    });
    modern.browser_open = keep_open;
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum BrowserItem {
    UserPreset {
        idx: usize,
        id: String,
        name: String,
    },
    Program {
        entry: String,
        badge: String,
        title: String,
    },
    OrganModel {
        key: &'static str,
        title: &'static str,
        model: OrganModel,
        b3_bass: bool,
    },
    SectionPreset {
        section: PresetSection,
        entry: String,
        badge: String,
        title: String,
    },
    PianoSample {
        entry: String,
        title: String,
    },
    SynthSample {
        entry: String,
        title: String,
    },
}

impl BrowserItem {
    fn fav_key(&self) -> &str {
        match self {
            Self::UserPreset { id, .. } => id,
            Self::Program { entry, .. }
            | Self::SectionPreset { entry, .. }
            | Self::PianoSample { entry, .. }
            | Self::SynthSample { entry, .. } => entry,
            Self::OrganModel { key, .. } => key,
        }
    }

    fn badge(&self) -> &str {
        match self {
            Self::UserPreset { id, .. } => id,
            Self::Program { badge, .. } | Self::SectionPreset { badge, .. } => badge,
            Self::OrganModel { .. } => "ORG",
            Self::PianoSample { .. } => "PNO",
            Self::SynthSample { .. } => "SYN",
        }
    }

    fn title(&self) -> &str {
        match self {
            Self::UserPreset { name, .. } => name,
            Self::Program { title, .. }
            | Self::SectionPreset { title, .. }
            | Self::PianoSample { title, .. }
            | Self::SynthSample { title, .. } => title,
            Self::OrganModel { title, .. } => title,
        }
    }

    fn hover_text(&self) -> Option<&str> {
        match self {
            Self::PianoSample { entry, title } | Self::SynthSample { entry, title }
                if entry != title =>
            {
                Some(entry)
            }
            Self::Program { entry, title, .. } | Self::SectionPreset { entry, title, .. }
                if entry != title =>
            {
                Some(entry)
            }
            _ => None,
        }
    }
}

fn section_presets_for(state: &Stage4PanelState, section: PresetSection) -> Vec<(String, String)> {
    let lib = &state.program_ui.library.presets;
    lib.occupied(section)
        .into_iter()
        .filter_map(|loc| {
            let entry = lib.entry_at(section, loc)?.to_string();
            let name = lib
                .name_at(section, loc)
                .unwrap_or_else(|| clean_preset_title(&entry).to_string());
            Some((entry, name))
        })
        .collect()
}

fn build_bank_filters(
    scope: BrowserScope,
    state: &Stage4PanelState,
    modern: &ModernUiState,
    library: &BackupLibraryState,
) -> Vec<(String, usize)> {
    match scope {
        BrowserScope::All => {
            let total = modern.user_presets.len() + library.programs.len();
            BANK_FILTERS
                .iter()
                .enumerate()
                .map(|(i, b)| {
                    let cnt = match i {
                        0 => total,
                        1 => modern.user_presets.len(),
                        _ => library
                            .programs
                            .iter()
                            .filter(|p| matches_bank_filter(p, b))
                            .count(),
                    };
                    ((*b).to_string(), cnt)
                })
                .collect()
        }
        BrowserScope::Organ => {
            let presets = section_presets_for(state, PresetSection::Organ).len();
            let mut out = vec![
                ("All Organ".to_string(), ORGAN_MODELS.len() + presets),
                ("Built-in Models".to_string(), ORGAN_MODELS.len()),
            ];
            if presets > 0 {
                out.push(("Backup Presets".to_string(), presets));
            }
            out
        }
        BrowserScope::Piano => {
            let presets = section_presets_for(state, PresetSection::Piano).len();
            let mut out = vec![
                ("All Piano".to_string(), library.pianos.len() + presets),
                ("Piano Samples".to_string(), library.pianos.len()),
            ];
            if presets > 0 {
                out.push(("Backup Presets".to_string(), presets));
            }
            out
        }
        BrowserScope::Synth => {
            let presets = section_presets_for(state, PresetSection::Synth).len();
            let mut out = vec![
                ("All Synth".to_string(), library.samples.len() + presets),
                ("Sample Library".to_string(), library.samples.len()),
            ];
            if presets > 0 {
                out.push(("Backup Presets".to_string(), presets));
            }
            out
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct CatOption {
    /// `None` = unfiltered ("All"); `Some(name)` = exact category identity.
    key: Option<String>,
    label: String,
    count: Option<usize>,
}

fn build_cat_filters(
    scope: BrowserScope,
    state: &Stage4PanelState,
    modern: &ModernUiState,
    library: &BackupLibraryState,
) -> Vec<CatOption> {
    match scope {
        BrowserScope::All => CAT_FILTERS
            .iter()
            .enumerate()
            .map(|(i, c)| CatOption {
                key: (i > 0).then(|| (*c).to_string()),
                label: (*c).to_string(),
                count: (i == 0).then_some(modern.user_presets.len() + library.programs.len()),
            })
            .collect(),
        BrowserScope::Organ => {
            let presets = section_presets_for(state, PresetSection::Organ);
            let mut out = vec![CatOption {
                key: None,
                label: "All".to_string(),
                count: Some(ORGAN_MODELS.len() + presets.len()),
            }];
            for cat in ["B3", "Vox", "Farfisa", "Pipe"] {
                let model_cnt = ORGAN_MODELS.iter().filter(|m| m.4 == cat).count();
                let preset_cnt = presets
                    .iter()
                    .filter(|(e, n)| matches_organ_category_for_state(state, e, n, cat))
                    .count();
                out.push(CatOption {
                    key: Some(cat.to_string()),
                    label: cat.to_string(),
                    count: Some(model_cnt + preset_cnt),
                });
            }
            out
        }
        BrowserScope::Piano => {
            let presets = section_presets_for(state, PresetSection::Piano);
            let mut out = vec![CatOption {
                key: None,
                label: "All".to_string(),
                count: Some(library.pianos.len() + presets.len()),
            }];
            for cat in PianoCategory::ALL {
                let sample_cnt = library.piano_types.iter().filter(|&&t| t == cat).count();
                let preset_cnt = presets
                    .iter()
                    .filter(|(e, n)| piano_preset_matches_cat(state, e, n, cat))
                    .count();
                out.push(CatOption {
                    key: Some(cat.label().to_string()),
                    label: cat.label().to_string(),
                    count: Some(sample_cnt + preset_cnt),
                });
            }
            out
        }
        BrowserScope::Synth => {
            let presets = section_presets_for(state, PresetSection::Synth);
            let mut counts: BTreeMap<String, usize> = BTreeMap::new();
            for entry in &library.samples {
                *counts
                    .entry(sample_category(entry).to_string())
                    .or_insert(0) += 1;
            }
            for (entry, _) in &presets {
                *counts
                    .entry(synth_preset_category(entry).to_string())
                    .or_insert(0) += 1;
            }
            let mut out = vec![CatOption {
                key: None,
                label: "All".to_string(),
                count: Some(library.samples.len() + presets.len()),
            }];
            for (cat, cnt) in counts {
                let label = if cat == "All" {
                    "All (Folder)".to_string()
                } else {
                    cat.clone()
                };
                out.push(CatOption {
                    key: Some(cat),
                    label,
                    count: Some(cnt),
                });
            }
            out
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn collect_browser_items(
    scope: BrowserScope,
    bank_idx: usize,
    selected_cat: Option<&str>,
    query: &str,
    fav_only: bool,
    state: &Stage4PanelState,
    modern: &ModernUiState,
    library: &BackupLibraryState,
) -> Vec<BrowserItem> {
    let mut items = Vec::new();
    match scope {
        BrowserScope::All => {
            if bank_idx == 0 || bank_idx == 1 {
                for (idx, up) in modern.user_presets.iter().enumerate() {
                    if !query.is_empty()
                        && !up.name.to_ascii_lowercase().contains(query)
                        && !up.id.to_ascii_lowercase().contains(query)
                    {
                        continue;
                    }
                    if let Some(cat) = selected_cat {
                        if !up.category.eq_ignore_ascii_case(cat) {
                            continue;
                        }
                    }
                    if fav_only && !modern.favorites.contains(&up.id) {
                        continue;
                    }
                    items.push(BrowserItem::UserPreset {
                        idx,
                        id: up.id.clone(),
                        name: up.name.clone(),
                    });
                }
            }
            if bank_idx != 1 {
                for entry in &library.programs {
                    if bank_idx >= 2
                        && bank_idx < BANK_FILTERS.len()
                        && !matches_bank_filter(entry, BANK_FILTERS[bank_idx])
                    {
                        continue;
                    }
                    let slot_info = library.program_slot_label(entry);
                    let (fallback_badge, clean_title) = parse_program_entry(entry);
                    let badge = slot_info
                        .as_ref()
                        .map(|(hw, _)| hw.as_str())
                        .unwrap_or(fallback_badge);
                    if let Some(cat) = selected_cat {
                        if !matches_program_category(clean_title, cat) {
                            continue;
                        }
                    }
                    if !query.is_empty()
                        && !matches_program_query(entry, clean_title, slot_info.as_ref(), query)
                    {
                        continue;
                    }
                    if fav_only && !modern.favorites.contains(entry) {
                        continue;
                    }
                    items.push(BrowserItem::Program {
                        entry: entry.clone(),
                        badge: badge.to_string(),
                        title: clean_title.to_string(),
                    });
                }
            }
        }
        BrowserScope::Organ => {
            if bank_idx == 0 || bank_idx == 1 {
                for (key, title, model, b3_bass, cat) in ORGAN_MODELS {
                    if let Some(sel_cat) = selected_cat {
                        if sel_cat != cat {
                            continue;
                        }
                    }
                    if !query.is_empty()
                        && !title.to_ascii_lowercase().contains(query)
                        && !cat.to_ascii_lowercase().contains(query)
                    {
                        continue;
                    }
                    if fav_only && !modern.favorites.contains(key) {
                        continue;
                    }
                    items.push(BrowserItem::OrganModel {
                        key,
                        title,
                        model,
                        b3_bass,
                    });
                }
            }
            if bank_idx == 0 || bank_idx == 2 {
                for (entry, name) in section_presets_for(state, PresetSection::Organ) {
                    if let Some(sel_cat) = selected_cat {
                        if !matches_organ_category_for_state(state, &entry, &name, sel_cat) {
                            continue;
                        }
                    }
                    if !query.is_empty()
                        && !name.to_ascii_lowercase().contains(query)
                        && !entry.to_ascii_lowercase().contains(query)
                    {
                        continue;
                    }
                    if fav_only && !modern.favorites.contains(&entry) {
                        continue;
                    }
                    items.push(BrowserItem::SectionPreset {
                        section: PresetSection::Organ,
                        entry,
                        badge: "ORG".to_string(),
                        title: name,
                    });
                }
            }
        }
        BrowserScope::Piano => {
            if bank_idx == 0 || bank_idx == 1 {
                for (i, entry) in library.pianos.iter().enumerate() {
                    if let Some(sel_cat) = selected_cat {
                        let cat_label = library
                            .piano_types
                            .get(i)
                            .map(|c| c.label())
                            .unwrap_or("Misc");
                        if cat_label != sel_cat {
                            continue;
                        }
                    }
                    let title = clean_sample_title(entry, ".npno");
                    if !query.is_empty()
                        && !entry.to_ascii_lowercase().contains(query)
                        && !title.to_ascii_lowercase().contains(query)
                    {
                        continue;
                    }
                    if fav_only && !modern.favorites.contains(entry) {
                        continue;
                    }
                    items.push(BrowserItem::PianoSample {
                        entry: entry.clone(),
                        title: title.to_string(),
                    });
                }
            }
            if bank_idx == 0 || bank_idx == 2 {
                for (entry, name) in section_presets_for(state, PresetSection::Piano) {
                    if let Some(sel_cat) = selected_cat {
                        let matches = PianoCategory::ALL
                            .into_iter()
                            .find(|c| c.label() == sel_cat)
                            .is_some_and(|c| piano_preset_matches_cat(state, &entry, &name, c));
                        if !matches {
                            continue;
                        }
                    }
                    if !query.is_empty()
                        && !name.to_ascii_lowercase().contains(query)
                        && !entry.to_ascii_lowercase().contains(query)
                    {
                        continue;
                    }
                    if fav_only && !modern.favorites.contains(&entry) {
                        continue;
                    }
                    items.push(BrowserItem::SectionPreset {
                        section: PresetSection::Piano,
                        entry,
                        badge: "PNO".to_string(),
                        title: name,
                    });
                }
            }
        }
        BrowserScope::Synth => {
            if bank_idx == 0 || bank_idx == 1 {
                for entry in &library.samples {
                    if let Some(sel_cat) = selected_cat {
                        if sample_category(entry) != sel_cat {
                            continue;
                        }
                    }
                    let title = clean_sample_title(entry, ".nsmp4");
                    if !query.is_empty()
                        && !entry.to_ascii_lowercase().contains(query)
                        && !title.to_ascii_lowercase().contains(query)
                    {
                        continue;
                    }
                    if fav_only && !modern.favorites.contains(entry) {
                        continue;
                    }
                    items.push(BrowserItem::SynthSample {
                        entry: entry.clone(),
                        title: title.to_string(),
                    });
                }
            }
            if bank_idx == 0 || bank_idx == 2 {
                for (entry, name) in section_presets_for(state, PresetSection::Synth) {
                    if let Some(sel_cat) = selected_cat {
                        if synth_preset_category(&entry) != sel_cat {
                            continue;
                        }
                    }
                    if !query.is_empty()
                        && !name.to_ascii_lowercase().contains(query)
                        && !entry.to_ascii_lowercase().contains(query)
                    {
                        continue;
                    }
                    if fav_only && !modern.favorites.contains(&entry) {
                        continue;
                    }
                    items.push(BrowserItem::SectionPreset {
                        section: PresetSection::Synth,
                        entry,
                        badge: "SYN".to_string(),
                        title: name,
                    });
                }
            }
        }
    }
    items
}

fn clean_sample_title<'a>(entry: &'a str, ext: &str) -> &'a str {
    let file = entry.rsplit('/').next().unwrap_or(entry);
    file.strip_suffix(ext).unwrap_or(file)
}

fn clean_preset_title(entry: &str) -> &str {
    let file = entry.rsplit('/').next().unwrap_or(entry);
    file.strip_suffix(".ns4o")
        .or_else(|| file.strip_suffix(".ns4n"))
        .or_else(|| file.strip_suffix(".ns4y"))
        .unwrap_or(file)
}

fn sample_category(entry: &str) -> &str {
    let mut parts = entry.split('/');
    match (parts.next(), parts.next(), parts.next()) {
        (Some(first), Some(second), Some(_)) if first.eq_ignore_ascii_case("Samp Lib") => second,
        (Some(first), Some(_), _) => first,
        _ => "Uncategorized",
    }
}

fn synth_preset_category(entry: &str) -> &str {
    if entry.starts_with("Synth Preset/") {
        "Presets"
    } else {
        sample_category(entry)
    }
}

fn piano_preset_matches_cat(
    state: &Stage4PanelState,
    entry: &str,
    name: &str,
    cat: PianoCategory,
) -> bool {
    if let Some(user) = state.program_ui.library.presets.user(entry) {
        let (a, b) = user.state.piano_categories();
        return a == Some(cat) || b == Some(cat);
    }
    piano_preset_category(entry, name) == cat
}

fn piano_preset_category(entry: &str, name: &str) -> PianoCategory {
    if let Some(cat) = PianoCategory::from_entry_path(entry) {
        return cat;
    }
    let low = name.to_ascii_lowercase();
    if low.contains("grand") || low.contains("steinway") || low.contains("royal") {
        PianoCategory::Grand
    } else if low.contains("upright") || low.contains("felt") || low.contains("bambino") {
        PianoCategory::Upright
    } else if low.contains("ep")
        || low.contains("rhodes")
        || low.contains("wurli")
        || low.contains("tine")
        || low.contains("mk1")
        || low.contains("mk2")
    {
        PianoCategory::Electric
    } else if low.contains("clav") {
        PianoCategory::Clav
    } else if low.contains("digital") || low.contains("dx") || low.contains("mks") {
        PianoCategory::Digital
    } else {
        PianoCategory::Misc
    }
}

fn matches_organ_category_for_state(
    state: &Stage4PanelState,
    entry: &str,
    name: &str,
    cat: &str,
) -> bool {
    if let Some(user) = state.program_ui.library.presets.user(entry) {
        let (a, b) = user.state.organ_models();
        let to_cat = |m: OrganModel| match m {
            OrganModel::B3 => "B3",
            OrganModel::Vox => "Vox",
            OrganModel::Farfisa => "Farfisa",
            OrganModel::Pipe1 | OrganModel::Pipe2 => "Pipe",
        };
        return a.is_some_and(|m| to_cat(m) == cat) || b.is_some_and(|m| to_cat(m) == cat);
    }
    matches_organ_category(entry, name, cat)
}

fn matches_organ_category(entry: &str, name: &str, cat: &str) -> bool {
    let hay = format!("{entry} {name}").to_ascii_lowercase();
    match cat {
        "B3" => {
            hay.contains("b3")
                || hay.contains("hammond")
                || hay.contains("jazz")
                || hay.contains("gospel")
        }
        "Vox" => hay.contains("vox"),
        "Farfisa" => hay.contains("farf"),
        "Pipe" => hay.contains("pipe") || hay.contains("church") || hay.contains("principal"),
        _ => true,
    }
}

fn matches_program_category(title: &str, cat: &str) -> bool {
    let t = title.to_ascii_lowercase();
    match cat {
        "Split / Layer" => {
            t.contains("split")
                || t.contains("layer")
                || t.contains('+')
                || t.contains(" & ")
                || t.contains("and ")
        }
        "Acoustic Piano" => {
            t.contains("grand")
                || t.contains("upright")
                || t.contains("piano")
                || t.contains("felt")
                || t.contains("royal")
                || t.contains("velvet")
                || t.contains("astoria")
                || t.contains("silver")
                || t.contains("white")
                || t.contains("studio")
        }
        "Electric Piano" => {
            t.contains("ep")
                || t.contains("rhodes")
                || t.contains("wurli")
                || t.contains("clav")
                || t.contains("tine")
                || t.contains("dx")
                || t.contains("reed")
                || t.contains("mk1")
                || t.contains("mk2")
        }
        "B3 Organ" => {
            t.contains("b3")
                || t.contains("organ")
                || t.contains("vox")
                || t.contains("farf")
                || t.contains("pipe")
                || t.contains("leslie")
                || t.contains("gospel")
                || t.contains("drawbar")
        }
        "Synth Pad" => {
            t.contains("pad")
                || t.contains("synth")
                || t.contains("string")
                || t.contains("warm")
                || t.contains("analog")
                || t.contains("poly")
                || t.contains("sweep")
                || t.contains("choir")
                || t.contains("brass")
                || t.contains("lead")
                || t.contains("arp")
        }
        "Bass" => t.contains("bass") || t.contains("sub") || t.contains("moog"),
        _ => true,
    }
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

fn paint_truncated_text(
    ui: &Ui,
    p: &egui::Painter,
    pos_left_center: egui::Pos2,
    max_width: f32,
    text: &str,
    font_id: egui::FontId,
    color: Color32,
) -> bool {
    let mut job = egui::text::LayoutJob::single_section(
        text.to_string(),
        egui::TextFormat {
            font_id,
            color,
            ..Default::default()
        },
    );
    job.wrap = egui::text::TextWrapping {
        max_width: max_width.max(8.0),
        max_rows: 1,
        break_anywhere: true,
        overflow_character: Some('…'),
    };
    let galley = ui.fonts(|f| f.layout_job(job));
    let elided = galley.elided;
    let pos = egui::Pos2::new(pos_left_center.x, pos_left_center.y - galley.size().y * 0.5);
    let clip = egui::Rect::from_min_max(
        egui::Pos2::new(pos_left_center.x, pos_left_center.y - 12.0),
        egui::Pos2::new(
            pos_left_center.x + max_width.max(8.0),
            pos_left_center.y + 12.0,
        ),
    );
    p.with_clip_rect(clip).galley(pos, galley, color);
    elided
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
    let count_reserve = if count.is_some() { 34.0 } else { 8.0 };
    let text_left = rect.left() + 8.0;
    let max_label_w = (rect.right() - count_reserve - text_left).max(16.0);
    let label_color = if active {
        ACCENT_PIANO
    } else {
        theme::text_secondary()
    };
    let elided = paint_truncated_text(
        ui,
        p,
        egui::Pos2::new(text_left, rect.center().y),
        max_label_w,
        label,
        egui::FontId::proportional(10.5),
        label_color,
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
    let clicked = resp.clicked();
    if elided {
        resp.on_hover_text(label);
    }
    clicked
}

fn preset_row(
    ui: &mut Ui,
    badge: &str,
    title: &str,
    hover_extra: Option<&str>,
    is_fav: bool,
    selected: bool,
) -> (bool, bool, bool, egui::Response) {
    let mut fav_clicked = false;
    let mut row_clicked = false;
    let mut row_dbl = false;
    let row_resp = ui
        .horizontal(|ui| {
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
            // Reserve right side for the 4 colored engine indicator dots so text never overlaps them.
            let dots_left = rect.right() - 40.0;
            let text_left = b_rect.right() + 8.0;
            let max_title_w = (dots_left - 6.0 - text_left).max(16.0);
            let elided = paint_truncated_text(
                ui,
                p,
                egui::Pos2::new(text_left, rect.center().y),
                max_title_w,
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
            if let Some(tip) = hover_extra {
                resp.on_hover_text(tip)
            } else if elided {
                resp.on_hover_text(title)
            } else {
                resp
            }
        })
        .inner;
    (fav_clicked, row_clicked, row_dbl, row_resp)
}

fn inspector_kv(ui: &mut Ui, key: &str, val: String, val_color: Color32) {
    ui.horizontal(|ui| {
        ui.label(egui::RichText::new(key).size(10.0).color(TEXT_MUTED));
        ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
            ui.add(
                egui::Label::new(
                    egui::RichText::new(val)
                        .size(10.5)
                        .strong()
                        .color(val_color),
                )
                .truncate(),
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

    fn populated_fixture() -> (Stage4PanelState, ModernUiState, BackupLibraryState) {
        let mut state = Stage4PanelState::default();
        state.program_ui.library.presets.set_factory(
            PresetSection::Piano,
            &[(0, "Piano Preset/Bank 1/Rhodes Warm.ns4n".to_string())],
        );
        state.program_ui.library.presets.set_factory(
            PresetSection::Synth,
            &[(0, "Synth Preset/Bank 1/Lead Saw.ns4y".to_string())],
        );
        let mut modern = ModernUiState::new(true);
        modern
            .user_presets
            .push(crate::modern_ui::state::UserPresetEntry {
                id: "U:01".to_string(),
                name: "My Custom Pad".to_string(),
                bank: "User Library".to_string(),
                category: "Synth Pad".to_string(),
                notes: String::new(),
                drawbars: [8, 8, 8, 0, 0, 0, 0, 0, 0],
                synth_cutoff: 0.5,
                synth_res: 0.2,
            });

        let mut library = BackupLibraryState::new();
        library.programs = vec![
            "Program/Bank A/Astoria Grand.ns4p".to_string(),
            "Program/Bank B/Gospel B3.ns4p".to_string(),
        ];
        library.pianos = vec![
            "Piano/Grand/White Grand XL 6.3.npno".to_string(),
            "Piano/Electric/EP1 Mk1 Low Deep 6.0.npno".to_string(),
        ];
        library.piano_types = vec![PianoCategory::Grand, PianoCategory::Electric];
        library.samples = vec![
            "Samp Lib/Strings Ensemble/SwingStr Leg Soft Cls_ProjectSAM 4.1.nsmp4".to_string(),
            "Samp Lib/Synth/Warm Analog Pad 4.0.nsmp4".to_string(),
        ];
        (state, modern, library)
    }

    #[test]
    fn synth_scope_shows_only_synth_items_and_synth_categories() {
        let (state, modern, library) = populated_fixture();
        let cats = build_cat_filters(BrowserScope::Synth, &state, &modern, &library);
        assert_eq!(
            cats,
            vec![
                CatOption {
                    key: None,
                    label: "All".to_string(),
                    count: Some(3),
                },
                CatOption {
                    key: Some("Presets".to_string()),
                    label: "Presets".to_string(),
                    count: Some(1),
                },
                CatOption {
                    key: Some("Strings Ensemble".to_string()),
                    label: "Strings Ensemble".to_string(),
                    count: Some(1),
                },
                CatOption {
                    key: Some("Synth".to_string()),
                    label: "Synth".to_string(),
                    count: Some(1),
                },
            ]
        );

        let all_synth = collect_browser_items(
            BrowserScope::Synth,
            0,
            None,
            "",
            false,
            &state,
            &modern,
            &library,
        );
        assert_eq!(all_synth.len(), 3);
        assert!(all_synth.iter().all(|it| matches!(
            it,
            BrowserItem::SynthSample { .. }
                | BrowserItem::SectionPreset {
                    section: PresetSection::Synth,
                    ..
                }
        )));

        let strings_only = collect_browser_items(
            BrowserScope::Synth,
            0,
            Some("Strings Ensemble"),
            "",
            false,
            &state,
            &modern,
            &library,
        );
        assert_eq!(strings_only.len(), 1);
        assert_eq!(
            strings_only[0].title(),
            "SwingStr Leg Soft Cls_ProjectSAM 4.1"
        );
    }

    #[test]
    fn synth_folder_named_all_is_distinct_from_unfiltered() {
        let (state, modern, mut library) = populated_fixture();
        library.samples.push("Samp Lib/All/Foo.nsmp4".to_string());
        let cats = build_cat_filters(BrowserScope::Synth, &state, &modern, &library);
        assert!(cats
            .iter()
            .any(|c| c.key.is_none() && c.label == "All" && c.count == Some(4)));
        assert!(cats.iter().any(|c| c.key.as_deref() == Some("All")
            && c.label == "All (Folder)"
            && c.count == Some(1)));

        let folder_all = collect_browser_items(
            BrowserScope::Synth,
            0,
            Some("All"),
            "",
            false,
            &state,
            &modern,
            &library,
        );
        assert_eq!(folder_all.len(), 1);
        assert_eq!(folder_all[0].title(), "Foo");
    }

    #[test]
    fn piano_scope_shows_only_piano_items_and_piano_categories() {
        let (state, modern, library) = populated_fixture();
        let cats = build_cat_filters(BrowserScope::Piano, &state, &modern, &library);
        assert_eq!(
            cats,
            vec![
                CatOption {
                    key: None,
                    label: "All".to_string(),
                    count: Some(3),
                },
                CatOption {
                    key: Some("Grand".to_string()),
                    label: "Grand".to_string(),
                    count: Some(1),
                },
                CatOption {
                    key: Some("Upright".to_string()),
                    label: "Upright".to_string(),
                    count: Some(0),
                },
                CatOption {
                    key: Some("Electric".to_string()),
                    label: "Electric".to_string(),
                    count: Some(2),
                },
                CatOption {
                    key: Some("Clav".to_string()),
                    label: "Clav".to_string(),
                    count: Some(0),
                },
                CatOption {
                    key: Some("Digital".to_string()),
                    label: "Digital".to_string(),
                    count: Some(0),
                },
                CatOption {
                    key: Some("Misc".to_string()),
                    label: "Misc".to_string(),
                    count: Some(0),
                },
            ]
        );

        let all_piano = collect_browser_items(
            BrowserScope::Piano,
            0,
            None,
            "",
            false,
            &state,
            &modern,
            &library,
        );
        assert_eq!(all_piano.len(), 3);
        assert!(all_piano.iter().all(|it| matches!(
            it,
            BrowserItem::PianoSample { .. }
                | BrowserItem::SectionPreset {
                    section: PresetSection::Piano,
                    ..
                }
        )));

        let grand_only = collect_browser_items(
            BrowserScope::Piano,
            0,
            Some("Grand"),
            "",
            false,
            &state,
            &modern,
            &library,
        );
        assert_eq!(grand_only.len(), 1);
        assert_eq!(grand_only[0].title(), "White Grand XL 6.3");

        let electric_only = collect_browser_items(
            BrowserScope::Piano,
            0,
            Some("Electric"),
            "",
            false,
            &state,
            &modern,
            &library,
        );
        assert_eq!(electric_only.len(), 2);
    }

    #[test]
    fn organ_scope_shows_only_organ_items_and_organ_categories() {
        let (state, modern, library) = populated_fixture();
        let all_cats = build_cat_filters(BrowserScope::All, &state, &modern, &library);
        assert_eq!(
            all_cats[0],
            CatOption {
                key: None,
                label: "All".to_string(),
                count: Some(3),
            }
        );

        let cats = build_cat_filters(BrowserScope::Organ, &state, &modern, &library);
        let cat_names: Vec<&str> = cats.iter().map(|c| c.label.as_str()).collect();
        assert_eq!(cat_names, vec!["All", "B3", "Vox", "Farfisa", "Pipe"]);

        let all_organ = collect_browser_items(
            BrowserScope::Organ,
            0,
            None,
            "",
            false,
            &state,
            &modern,
            &library,
        );
        assert_eq!(all_organ.len(), ORGAN_MODELS.len());
        assert!(all_organ
            .iter()
            .all(|it| matches!(it, BrowserItem::OrganModel { .. })));

        let b3_only = collect_browser_items(
            BrowserScope::Organ,
            0,
            Some("B3"),
            "",
            false,
            &state,
            &modern,
            &library,
        );
        assert_eq!(b3_only.len(), 2);
    }

    #[test]
    fn user_organ_preset_classifies_by_enabled_layer() {
        let mut engine = nord_core::engine::Stage4Engine::new(48_000.0);
        OrganEdit::Model {
            model: OrganModel::B3,
            b3_bass: false,
        }
        .apply(&mut engine);
        engine.organ_b.model = OrganModel::Vox;
        // Disable OrganA, enable OrganB (which holds Vox while inactive OrganA holds B3).
        engine.scene.scene_1_mask = 1 << (nord_core::morph::LayerId::OrganB as u8);
        let mut state = Stage4PanelState::default();
        let entry = state
            .program_ui
            .library
            .presets
            .store_user(
                0,
                crate::panel::bay_program::preset_user::UserPreset {
                    name: "My Patch".to_string(),
                    section: PresetSection::Organ,
                    state: engine.capture_state(),
                    base: None,
                },
            )
            .expect("store_user");
        assert!(matches_organ_category_for_state(
            &state, &entry, "My Patch", "Vox"
        ));
        assert!(!matches_organ_category_for_state(
            &state, &entry, "My Patch", "B3"
        ));
    }

    #[test]
    fn user_piano_preset_classifies_by_saved_category() {
        let mut engine = nord_core::engine::Stage4Engine::new(48_000.0);
        engine.piano_a.category = PianoCategory::Grand;
        engine.scene.scene_1_mask = 1 << (nord_core::morph::LayerId::PianoA as u8);
        let mut state = Stage4PanelState::default();
        let entry = state
            .program_ui
            .library
            .presets
            .store_user(
                0,
                crate::panel::bay_program::preset_user::UserPreset {
                    name: "My Patch".to_string(),
                    section: PresetSection::Piano,
                    state: engine.capture_state(),
                    base: None,
                },
            )
            .expect("store_user");

        assert!(piano_preset_matches_cat(
            &state,
            &entry,
            "My Patch",
            PianoCategory::Grand
        ));
        assert!(!piano_preset_matches_cat(
            &state,
            &entry,
            "My Patch",
            PianoCategory::Misc
        ));

        let cats = build_cat_filters(
            BrowserScope::Piano,
            &state,
            &ModernUiState::new(true),
            &BackupLibraryState::new(),
        );
        let grand_cnt = cats
            .iter()
            .find(|c| c.key.as_deref() == Some("Grand"))
            .unwrap()
            .count;
        assert_eq!(grand_cnt, Some(1));
    }

    #[test]
    fn preset_browser_renders_cleanly() {
        let ctx = egui::Context::default();
        let (audio, _rx) = AudioHandle::new();
        let (mut state, mut modern, mut library) = populated_fixture();
        modern.browser_open = true;
        for scope in [
            BrowserScope::All,
            BrowserScope::Organ,
            BrowserScope::Piano,
            BrowserScope::Synth,
        ] {
            modern.browser_scope = scope;
            let _ = ctx.run(egui::RawInput::default(), |ctx| {
                render_preset_browser(ctx, &mut state, &mut modern, &audio, &mut library);
            });
        }
        modern.browser_scope = BrowserScope::All;
        modern.browser_selected = Some("U:01".to_string());
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            render_preset_browser(ctx, &mut state, &mut modern, &audio, &mut library);
        });
    }
}
