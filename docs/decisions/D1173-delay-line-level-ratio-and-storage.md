### D1173. The delay line gets the firmware level ratio and 16-bit storage, opt-in (`--fx-delay-line`)

- **Status:** proposed 2026-12-22
- **Decided by:** task of the coordinating session (port by program count, always opt-in); the repo owner reviews, no default flip.
- **Context:** the engine delay had the firmware matrix, all-passes and time law. Routine `0x1206B0` also scales what it writes by `clamp(peak(sends) / peak(filtered), 0.25, 1.5)` and stores it as 16-bit floats. 148 factory programs have the delay on.
- **Decision:** `FirmwareFx::delay_line` (default off, not in `ALL`) adds that stage to the line write and runs the `kDlyFbkFilt` all-passes.
- **Why:** it matches the oracle-verified routine port on ratio and line words, and needs no firmware tables. Without it a filtered feedback loop loses level on every repeat, which the firmware does not.
- **Alternatives:** run the whole routine port in the chain (rejected: its echo memory and time words are not those of the synth and piano units); flip the default (rejected: the FX bus scale is ASSUMED).
- **Correction (2026-12-22):** the meter decay and ratio smoothing are per call, and piano and organ units run at half the synth frame rate. They now convert at the unit's rate; the first version used the synth rate for all.
- **Update (2026-12-22):** the unit rates used above are half the true ones: synth units run at 86,805 Hz, piano and organ units at 43,402 Hz ([fx-unit-rates](../research/fx-unit-rates.md)). The stage now converts with the true rates.
- **Impact:** `crates/nord-core/src/fx/{fw_delay_line,delay,firmware_fx,firmware_fx_ports,mod}.rs`, `render_opts.rs`, [effects-and-routing](../specs/effects-and-routing.md), [fx-delay-line](../research/fx-delay-line.md).
