//! Shared header row of a bay strip: `[power] NAME [preset field ........] [chips]`.
//!
//! The chips are laid out first, right to left, and the preset field takes whatever width is
//! left, so the field can never run under a chip (the old code reserved a hard-coded width that
//! went stale when the Init chip was added).

use super::sound_pill_button;
use egui::{Color32, Id, Rect, Ui};

/// Narrowest the preset field may get before it just clips its label.
const MIN_FIELD_W: f32 = 24.0;

/// Rectangles of one laid-out header: the preset field and the whole chip group.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct HeaderRects {
    pub field: Rect,
    pub chips: Rect,
}

/// Memory key under which `sound_header` publishes the rects of the header named `name`.
pub(super) fn rects_id(name: &str) -> Id {
    Id::new(("ndm1_bay_header_rects", name.to_owned()))
}

/// Lays out `chips` right-aligned (first widget added is the rightmost), then the preset field
/// filling the rest of the row. Returns whether the field was clicked. Must be called inside a
/// `ui.horizontal`, after the power button and the title label.
pub(super) fn sound_header(
    ui: &mut Ui,
    name: &str,
    label: &str,
    accent: Color32,
    chips: impl FnOnce(&mut Ui),
) -> bool {
    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
        let chips_rect = ui.scope(chips).response.rect;
        let w = ui.available_width().max(MIN_FIELD_W);
        let (clicked, field) = sound_pill_button(ui, label, accent, w);
        #[cfg(test)]
        ui.ctx()
            .data_mut(|d| d.insert_temp(rects_id(name).with("label"), label.to_owned()));
        ui.ctx().data_mut(|d| {
            d.insert_temp(
                rects_id(name),
                HeaderRects {
                    field,
                    chips: chips_rect,
                },
            )
        });
        clicked
    })
    .inner
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::audio::AudioHandle;
    use crate::library::BackupLibraryState;
    use crate::modern_ui::bays::{render_organ_bay, render_piano_bay, render_synth_bay};
    use crate::modern_ui::state::ModernUiState;
    use crate::panel::Stage4PanelState;

    fn headers_at(width: f32, ppp: f32) -> Vec<(&'static str, Option<HeaderRects>)> {
        let ctx = egui::Context::default();
        let (audio, _rx) = AudioHandle::new();
        let mut state = Stage4PanelState::default();
        let mut modern = ModernUiState::new(true);
        let library = BackupLibraryState::new();
        let mut input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(width, 900.0),
            )),
            ..Default::default()
        };
        input
            .viewports
            .entry(egui::ViewportId::ROOT)
            .or_default()
            .native_pixels_per_point = Some(ppp);
        for _ in 0..2 {
            let _ = ctx.run(input.clone(), |ctx| {
                egui::CentralPanel::default().show(ctx, |ui| {
                    // Each strip gets half the window, like the two-column Modern UI.
                    ui.set_max_width(width / 2.0);
                    render_organ_bay(ui, &mut state, &mut modern, &audio);
                    render_piano_bay(ui, &mut state, &mut modern, &audio, &library);
                    render_synth_bay(ui, &mut state, &mut modern, &audio);
                });
            });
        }
        ["organ", "piano", "synth"]
            .into_iter()
            .map(|n| (n, ctx.data(|d| d.get_temp::<HeaderRects>(rects_id(n)))))
            .collect()
    }

    #[test]
    fn preset_field_never_overlaps_header_chips() {
        for ppp in [1.0, 1.5] {
            for width in [1000.0_f32, 1300.0, 1600.0, 2000.0] {
                for (name, rects) in headers_at(width, ppp) {
                    let r = rects.unwrap_or_else(|| panic!("{name} header not laid out"));
                    assert!(
                        r.field.right() <= r.chips.left() + 0.01,
                        "{name} at {width}px x{ppp}: field {:?} overlaps chips {:?}",
                        r.field,
                        r.chips
                    );
                    assert!(
                        r.field.width() >= MIN_FIELD_W - 0.01,
                        "{name} field collapsed"
                    );
                }
            }
        }
    }

    #[test]
    fn each_field_names_the_focused_layers_sound() {
        use crate::modern_ui::zones::Section;
        use nord_core::organ::OrganModel;

        let ctx = egui::Context::default();
        let (audio, _rx) = AudioHandle::new();
        let mut state = Stage4PanelState {
            loaded_piano_name: Some("Grand".into()),
            loaded_piano_b_name: Some("Rhodes".into()),
            loaded_sample_name: Some("Flute".into()),
            loaded_sample_bc_names: [None, Some("Strings".into())],
            ..Stage4PanelState::default()
        };
        let mut modern = ModernUiState::new(true);
        modern.organ_view_b.model = OrganModel::Vox;
        modern.kb.select_layer(Section::Organ, 1);
        modern.kb.select_layer(Section::Piano, 1);
        modern.kb.select_layer(Section::Synth, 2);
        let library = BackupLibraryState::new();
        let _ = ctx.run(egui::RawInput::default(), |ctx| {
            egui::CentralPanel::default().show(ctx, |ui| {
                render_organ_bay(ui, &mut state, &mut modern, &audio);
                render_piano_bay(ui, &mut state, &mut modern, &audio, &library);
                render_synth_bay(ui, &mut state, &mut modern, &audio);
            });
        });
        let label = |n| ctx.data(|d| d.get_temp::<String>(rects_id(n).with("label")));
        assert_eq!(label("organ").as_deref(), Some("Vox Classic"));
        assert_eq!(label("piano").as_deref(), Some("Rhodes"));
        assert_eq!(label("synth").as_deref(), Some("Strings"));
    }
}
