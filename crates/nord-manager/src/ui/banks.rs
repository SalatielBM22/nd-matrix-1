//! The centre: the eight banks of the base backup as 8 x 8 slot grids, and the slot editor.

use super::text::slot_text;
use super::{ManagerApp, CHANGED, SELECTED};
use crate::plan::{Plan, SlotId};
use crate::{bank_letter, slot_label, BANKS, PER_BANK};
use eframe::egui::{self, RichText};

/// Width of a slot button: eight fit beside the library panel in a 1280 px window.
const SLOT_W: f32 = 104.0;
const SLOT_H: f32 = 44.0;

/// The slots whose content differs from the base backup.
fn changed_slots(plan: &Plan) -> Vec<SlotId> {
    plan.changes().iter().map(|(slot, _)| *slot).collect()
}

impl ManagerApp {
    pub(super) fn banks(&mut self, ui: &mut egui::Ui) {
        if self.plan.is_none() {
            ui.centered_and_justified(|ui| ui.label("Open a .ns4b backup to see its banks."));
            return;
        }
        ui.horizontal(|ui| {
            for b in 0..BANKS {
                let text = format!("Bank {}", bank_letter(b));
                ui.selectable_value(&mut self.bank, b, text);
            }
        });
        self.slot_grid(ui);
        ui.separator();
        self.slot_editor(ui);
    }

    /// The 64 slots of the shown bank; a click selects, or completes a pending move.
    fn slot_grid(&mut self, ui: &mut egui::Ui) {
        let Some(plan) = &mut self.plan else { return };
        let changed = changed_slots(plan);
        let mut clicked = None;
        egui::Grid::new("slots").spacing([4.0, 4.0]).show(ui, |ui| {
            for loc in 0..PER_BANK {
                let slot = (self.bank, loc);
                let name = plan.get(slot).map(|s| s.name.as_str());
                let mut button =
                    egui::Button::new(slot_text(slot, name)).min_size(egui::vec2(SLOT_W, SLOT_H));
                if self.selected == Some(slot) {
                    button = button.stroke(egui::Stroke::new(2.0_f32, SELECTED));
                } else if changed.contains(&slot) {
                    button = button.stroke(egui::Stroke::new(2.0_f32, CHANGED));
                }
                if ui.add(button).clicked() {
                    clicked = Some(slot);
                }
                if loc % 8 == 7 {
                    ui.end_row();
                }
            }
        });
        if let Some(slot) = clicked {
            if let Some(from) = self.moving.take() {
                plan.swap(from, slot);
            }
            self.selected = Some(slot);
            self.rename = plan.get(slot).map(|s| s.name.clone()).unwrap_or_default();
        }
    }

    /// Rename, move / swap and clear for the selected slot.
    fn slot_editor(&mut self, ui: &mut egui::Ui) {
        let Some(plan) = &mut self.plan else { return };
        let Some(slot) = self.selected else {
            ui.label("Click a slot to edit it.");
            return;
        };
        ui.label(RichText::new(format!("Slot {}", slot_label(slot.0, slot.1))).strong());
        let Some(current) = plan.get(slot).cloned() else {
            ui.label("Empty. Use \"Place\" next to a program on the left to bring it here.");
            return;
        };
        ui.label(format!(
            "From: {} · {}",
            self.libs[current.lib].label, current.entry
        ));
        ui.horizontal(|ui| {
            ui.text_edit_singleline(&mut self.rename);
            if ui.button("Rename").clicked() {
                plan.rename(slot, &self.rename);
            }
            if ui.button("Move / swap...").clicked() {
                self.moving = Some(slot);
            }
            if ui.button("Clear").clicked() {
                plan.clear(slot);
                if self.moving == Some(slot) {
                    self.moving = None;
                }
            }
        });
        if self.moving == Some(slot) {
            ui.label(RichText::new("Click the destination slot.").color(SELECTED));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::library::fixtures::base;

    #[test]
    fn changed_slots_are_the_ones_that_differ_from_the_base() {
        let lib = base();
        let mut plan = Plan::new(0, &lib);
        assert!(changed_slots(&plan).is_empty());
        plan.rename((0, 0), "Warm 2");
        plan.clear((0, 1));
        assert_eq!(changed_slots(&plan), vec![(0, 0), (0, 1)]);
    }
}
