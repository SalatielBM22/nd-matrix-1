//! The bar shown while Windows stretches the editor (issue #994, D502).
//!
//! A host window that is not DPI aware (Ableton Live with "Auto-Scale Plug-In Window" on) is drawn
//! at 96 DPI and enlarged by Windows. A plug-in cannot draw a sharp child window inside it, so the
//! editor says why it is blurry and how to fix it.

use nih_plug_egui::egui::{Context, TopBottomPanel};

/// The notice for a window enlarged `factor` times.
fn text(factor: f32) -> String {
    format!(
        "Blurry? Windows is enlarging this window {:.0} %. In Ableton Live, turn off \
         Auto-Scale Plug-In Window for ND Matrix 1, then remove and add the plug-in again.",
        factor * 100.0
    )
}

/// Draw the bar above the editor while `stretch` is set and the user has not closed it.
pub(super) fn show(ctx: &Context, stretch: Option<f32>, dismissed: &mut bool) {
    let Some(factor) = stretch.filter(|_| !*dismissed) else {
        return;
    };
    TopBottomPanel::top("nd-matrix-1-stretch-notice").show(ctx, |ui| {
        ui.horizontal_wrapped(|ui| {
            if ui.button("\u{d7}").on_hover_text("Close").clicked() {
                *dismissed = true;
            }
            ui.label(text(factor));
        });
    });
}

#[cfg(test)]
mod tests {
    use super::super::draw::{draw_editor, EditorState, DEFAULT_SIZE};
    use super::super::index::ParamIndex;
    use super::super::notes::note_queue;
    use super::super::sink::test_support::Recorder;
    use crate::params::Stage4Params;
    use nih_plug_egui::egui::{Context, Pos2, RawInput, Rect, Shape, Vec2};
    use nih_plug_egui::EguiState;
    use std::sync::Arc;

    fn mentions_auto_scale(shape: &Shape) -> bool {
        match shape {
            Shape::Text(text) => text.galley.text().contains("Auto-Scale Plug-In Window"),
            Shape::Vec(shapes) => shapes.iter().any(mentions_auto_scale),
            _ => false,
        }
    }

    /// The whole editor frame: the notice appears only while the window is stretched.
    #[test]
    fn a_stretched_editor_says_how_to_get_a_sharp_one() {
        let params = Stage4Params::default();
        let index = Arc::new(ParamIndex::new(&params));
        let (tx, _rx) = note_queue(8);
        let (load_tx, _load_rx) = crate::loader::load_queue(4);
        let mut st = EditorState::with_library(index, tx, load_tx, Default::default(), None);
        let egui_state = EguiState::from_size(DEFAULT_SIZE.0, DEFAULT_SIZE.1);
        let ctx = Context::default();
        let shown = |st: &mut EditorState| {
            let raw = RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(1280.0, 820.0))),
                ..Default::default()
            };
            // egui sizes a new panel on its first frame and paints it from the next.
            let mut found = false;
            for _ in 0..2 {
                let out = ctx.run(raw.clone(), |ctx| {
                    draw_editor(ctx, &egui_state, st, Recorder::default());
                });
                found = out.shapes.iter().any(|s| mentions_auto_scale(&s.shape));
            }
            found
        };
        assert!(!shown(&mut st), "native resolution");
        egui_state.set_host_stretch(Some(3.0));
        assert!(shown(&mut st), "stretched");
        st.stretch_dismissed = true;
        assert!(!shown(&mut st), "closed by the user");
    }

    #[test]
    fn the_notice_names_the_windows_scale() {
        assert!(super::text(3.0).contains("300 %"));
    }
}
