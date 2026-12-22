# Vendored egui-baseview

Copy of `egui-baseview` from https://github.com/BillyDM/egui-baseview (rev `ec70c3fe6b2f070dcacbc22924431edbe24bd1c0`, MIT, see `LICENSE`), used through `[patch]` in the workspace `Cargo.toml`.

Local changes (issue #919):

1. `src/window.rs`: Handle `baseview::MouseEvent::DragEntered`, `DragMoved`, `DragLeft`, and `DragDropped` for `DropData::Files`, populating `egui_input.hovered_files` / `dropped_files` and returning `EventStatus::AcceptDrop(DropEffect::Copy)` so OLE drag-and-drop works inside DAW plugin windows (Windows/macOS/Linux).
2. `src/window.rs`: Sync `egui_input.modifiers` from `event.modifiers` on every `Event::Keyboard` (not only standalone modifier key presses, which DAW hosts often intercept) and emit `egui::Event::Paste` on paste shortcuts instead of `Event::Text`.
3. `src/window.rs`: Honour egui's zoom factor (`Context::set_zoom_factor`, the Modern UI text size): the screen rect, pointer and scroll conversions divide by it and the renderer uses `FullOutput::pixels_per_point`, so layout, hit-testing and tessellation share one `pixels_per_point`.
4. `src/repaint_filter.rs`, `src/window.rs`: skip tessellation, GL paint and buffer swap when shapes, textures and surface equal the painted frame, with a 250 ms heartbeat (D443). Tested from `nord-plugin` (`editor/idle_repaint_tests.rs`).
5. `src/pass_gate.rs`, `src/window.rs`: with a `ChangeProbe` in the context, skip the whole egui pass until input, a resize, the delay the last pass asked for, a change the probe reports or a 250 ms heartbeat (D463). `nih_plug_egui` then stops requesting a repaint every tick. Tested from `nord-plugin` (`editor/idle_repaint_tests.rs`).
