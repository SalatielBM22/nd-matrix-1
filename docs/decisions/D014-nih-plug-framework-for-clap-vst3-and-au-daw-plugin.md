### D14. NIH-plug framework for CLAP, VST3, and AU DAW plugin architecture

- **Status:** accepted 2026-11-11
- **Decided by:** Yuri Olive
- **Context:** To host the ND Matrix 1 across all major DAWs (Reaper, Bitwig, Ableton Live, Logic Pro, Studio One, FL Studio, Cubase), the plugin must provide CLAP and VST3 binaries natively, support AUv2 via wrapper on Apple platforms, preserve real-time audio safety, support multitimbral multi-channel routing, expose all 7-layer parameters with stable automation IDs, and allow backwards-compatible state serialization.
- **Decision:** Use `nih-plug` as the unified plugin framework (`crates/nord-plugin`), leveraging its native CLAP and VST3 wrappers, `clap-wrapper` for Audio Unit, sample-accurate transport and event handlers, and parameter management macros.
- **Why:** Avoids rewriting DSP logic; supports all required formats from a single trait implementation; guarantees real-time zero-allocation processing; integrates directly with existing `Stage4Engine` and `ProgramDecoded` preset serialization.
- **Alternatives:** `clack-plugin` (CLAP only, lacks native VST3 and AU wrappers); manual C-FFI / COM shims (unmaintainable boilerplate).
- **Impact:** Adds `crates/nord-plugin` workspace crate with targets for CLAP, VST3, and Standalone.
