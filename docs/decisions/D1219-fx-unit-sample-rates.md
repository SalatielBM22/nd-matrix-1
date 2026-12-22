### D1219. The delay stages use the true unit sample rates; the default filter's corners stay

- **Status:** proposed 2026-12-22
- **Decided by:** task of the coordinating session (match the firmware, never change a default); the repo owner reviews and decides the filter flip.
- **Context:** synth FX units run at 86,804.69 Hz and piano and organ units at 43,402.34 Hz, twice what the port assumed ([fx-unit-rates](../research/fx-unit-rates.md)). The delay line and Analog stages are opt-in; the feedback filter is on by default (D1152).
- **Decision:** correct the two opt-in stages. Keep the default filter and add `FirmwareFx::delay_fb_unit_rate` (default off, not in `ALL`) for the firmware's corners, an octave up.
- **Why:** the opt-in stages exist to match the firmware and change no default render. The filter changes the sound of every program with the delay on, and its D22 guard numbers were not measured.
- **Alternatives:** correct the default filter in place (rejected: a default change); let `delay_line` or `delay_analog_fw` imply the new corners (rejected: one switch, one effect).
- **Impact:** `crates/nord-core/src/fx/{fw_delay_analog,fw_delay_line,fw_delay_fb,delay,firmware_fx,firmware_fx_ports}.rs`, `render_opts.rs`, `tools/{fx_delay_unit_rate,fx_delay_fb_words}.py`, [effects-and-routing](../specs/effects-and-routing.md). Corrects D1173 and D1177. Default renders are unchanged.
