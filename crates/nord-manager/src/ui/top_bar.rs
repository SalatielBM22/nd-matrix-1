//! The top bar: open, save and export buttons, the base summary and the status line.

use super::text::count;
use super::{ManagerApp, ERROR};
use crate::plan::Plan;
use eframe::egui::{self, RichText};

impl ManagerApp {
    pub(super) fn top_bar(&mut self, ui: &mut egui::Ui) {
        ui.horizontal_wrapped(|ui| {
            let busy = self.job.is_some();
            if ui.button("📂 Open backup or bundle...").clicked() {
                self.pick_and_open();
            }
            let dirty = self.plan.as_ref().is_some_and(Plan::is_dirty);
            if ui
                .add_enabled(dirty && !busy, egui::Button::new("💾 Save backup as..."))
                .clicked()
            {
                self.start_save();
            }
            let export = format!("📦 {}", export_label(self.picks.len()));
            if ui
                .add_enabled(!self.picks.is_empty() && !busy, egui::Button::new(export))
                .clicked()
            {
                self.start_export();
            }
            if let Some(plan) = &self.plan {
                ui.separator();
                ui.label(base_summary(
                    &self.libs[plan.base].label,
                    plan.len(),
                    plan.changes().len(),
                ));
            }
        });
        ui.label(RichText::new(&self.status).small());
        if let Some(e) = &self.error {
            ui.label(RichText::new(e).small().color(ERROR));
        }
    }
}

/// Label of the export button.
fn export_label(picked: usize) -> String {
    format!(
        "Export {} as bundle...",
        count(picked, "program", "programs")
    )
}

/// The line about the base backup.
fn base_summary(label: &str, programs: usize, pending: usize) -> String {
    format!(
        "Base: {label} · {} · {} pending",
        count(programs, "program", "programs"),
        count(pending, "change", "changes")
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_count_what_they_name() {
        assert_eq!(export_label(1), "Export 1 program as bundle...");
        assert_eq!(export_label(3), "Export 3 programs as bundle...");
        assert_eq!(
            base_summary("Factory.ns4b", 512, 1),
            "Base: Factory.ns4b · 512 programs · 1 change pending"
        );
    }
}
