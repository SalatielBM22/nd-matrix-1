### D443. The plugin editor paints only when the picture changes
- **Status:** proposed (renumber on merge; D441 and D442 are used by sibling pull requests).
- **Decided by:** performance task for issue #691; owner approval by merging.
- **Context:** `nih_plug_egui` requests a repaint on every frame tick (15 ms on Windows), so an idle editor tessellated 890 shapes (36k vertices), drew and swapped with vsync on the host's UI thread about 64 times a second. A #691 report says the DAW bogs down with the plugin idle.
- **Decision:** `egui-baseview` (vendored) keeps the last painted shapes and surface and skips tessellation, paint and swap while they are equal and no texture changed, painting anyway every 250 ms (ASSUMED).
- **Why:** Same pixels, about 4 paints a second when idle. The egui pass still runs every tick, so input and meters react as before.
- **Measured:** standalone plugin build under Xvfb with llvmpipe (sRGB off for the test, 4 vCPU Linux x86_64), 20 s with no input: 249 percent of one core before, 52 percent after. Screenshots after a click and after unmap and map are identical between builds and to the first paint. Not measured on Windows, macOS, a GPU or inside a DAW.
- **Alternatives:** `request_repaint_after` in `nih_plug_egui` (the fork reschedules the deadline on every tick, so it would never paint); a lower frame timer (slows input).
- **Impact:** `vendor/egui-baseview/{src/repaint_filter.rs,src/window.rs}`, `nord-plugin` dev-dependency and `editor/idle_repaint_tests.rs`, [daw-plugin](../specs/daw-plugin.md). The standalone `nord-gui` app (eframe) is unchanged.
