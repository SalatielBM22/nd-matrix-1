//! The left panel: the open libraries and the programs of the selected one.

use super::text::{count, sounds_tooltip};
use super::ManagerApp;
use crate::bundle;
use crate::slot_label;
use eframe::egui::{self, RichText};

/// `true` when `name` matches the search text (case-insensitive, empty matches all).
fn matches_filter(name: &str, filter: &str) -> bool {
    filter.is_empty() || name.to_lowercase().contains(&filter.to_lowercase())
}

impl ManagerApp {
    pub(super) fn library_panel(&mut self, ui: &mut egui::Ui) {
        ui.heading("Libraries");
        let base = self.plan.as_ref().map(|p| p.base);
        for (i, lib) in self.libs.iter().enumerate() {
            let mark = if Some(i) == base { "★ " } else { "" };
            let text = format!("{mark}{} ({})", lib.label, lib.programs.len());
            ui.selectable_value(&mut self.view_lib, i, text);
        }
        if self.libs.is_empty() {
            ui.label("None open. Drop files on this window.");
            return;
        }
        if base.is_none() {
            ui.label(RichText::new("Open a .ns4b to get banks to organize.").small());
        }
        ui.separator();
        ui.horizontal(|ui| {
            ui.label("Search:");
            ui.text_edit_singleline(&mut self.filter);
        });
        let target = self
            .selected
            .or_else(|| self.plan.as_ref().and_then(|p| p.first_free((0, 0))));
        let lib_id = self.view_lib.min(self.libs.len() - 1);
        let mut place = None;
        egui::ScrollArea::vertical().show(ui, |ui| {
            for p in &self.libs[lib_id].programs {
                if !matches_filter(&p.name, &self.filter) {
                    continue;
                }
                ui.horizontal(|ui| {
                    let mut on = self
                        .picks
                        .iter()
                        .any(|k| k.lib == lib_id && k.entry == p.entry);
                    if ui
                        .checkbox(&mut on, "")
                        .on_hover_text("Include in the bundle")
                        .changed()
                    {
                        if on {
                            self.picks.push(bundle::pick(lib_id, &p.entry));
                        } else {
                            self.picks
                                .retain(|k| !(k.lib == lib_id && k.entry == p.entry));
                        }
                    }
                    let can_place = self.plan.is_some() && target.is_some();
                    if ui
                        .add_enabled(can_place, egui::Button::new("Place"))
                        .on_hover_text("Place on the selected slot (or the first free one)")
                        .clicked()
                    {
                        place = target.map(|t| (t, p.entry.clone(), p.name.clone()));
                    }
                    let warn = if p.missing_sounds > 0 { " ⚠" } else { "" };
                    ui.label(format!("{} {}{warn}", slot_label(p.bank, p.loc), p.name))
                        .on_hover_text(sounds_tooltip(&p.sounds, p.missing_sounds));
                });
            }
        });
        if let (Some((slot, entry, name)), Some(plan)) = (place, &mut self.plan) {
            plan.place(slot, lib_id, &entry, &name);
            self.selected = Some(slot);
            self.rename = name;
        }
        let lib = &self.libs[lib_id];
        if lib.skipped_programs > 0 {
            ui.label(
                RichText::new(format!(
                    "{} could not be read.",
                    count(lib.skipped_programs, "program", "programs")
                ))
                .small(),
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_search_ignores_case_and_an_empty_search_matches_everything() {
        assert!(matches_filter("Grand Lady", ""));
        assert!(matches_filter("Grand Lady", "lady"));
        assert!(matches_filter("grand lady", "GRAND"));
        assert!(!matches_filter("Grand Lady", "organ"));
    }
}
