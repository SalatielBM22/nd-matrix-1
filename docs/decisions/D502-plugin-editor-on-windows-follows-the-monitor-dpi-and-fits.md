### D502. Plugin editor on Windows follows the monitor DPI and fits the work area

- **Status:** proposed 2026-12-22 (renumber on merge). Not verified on Windows or in a host.
- **Decided by:** bug fix for issue #994.
- **Context:** On a 300 % 4K display the editor was tiny in one host (scale fixed at 1.0 when the host sets no content scale, or sets it after the editor opened) and clipped in Ableton Live with "Auto-Scale Plug-in Window" off (1280 x 820 at 3.0 is 3840 x 2460). The standalone app, which follows the system scale, looked right.
- **Decision:** In `vendor/nih_plug_egui`, on Windows only: a host factor, when accepted, wins. Without one the editor renders at the monitor DPI and `Editor::size()` includes it. In both cases the logical size is shrunk per axis to 90 % of the monitor work area (`ASSUMED`) when the editor opens; dragging an open window is not limited.
- **Why:** A DPI-unaware host gets 96 from the DPI queries, so its stretched window is unchanged. The Modern UI is responsive, so a smaller logical window stays usable.
- **Alternatives:** Patch the `nih_plug` wrappers to detect the DPI (rejected: vendors a second crate); lower the default size (rejected: does not fix the small UI and still clips at high scales); egui zoom (rejected: does not size the host window).
- **Impact:** `vendor/nih_plug_egui` (`dpi.rs`, `editor.rs`, `lib.rs`), [daw-plugin](../specs/daw-plugin.md). macOS and Linux unchanged. A shrunk size is the one saved with the project.
