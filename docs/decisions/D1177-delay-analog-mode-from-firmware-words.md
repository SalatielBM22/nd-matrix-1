### D1177. Delay Analog mode gets what the firmware turns on, opt-in (`--fx-delay-analog`)

- **Status:** proposed 2026-12-22
- **Decided by:** task of the coordinating session (port by program count, always opt-in); the repo owner reviews, no default flip.
- **Context:** the engine used `tanh(1.15 x)` and an 80 ms slew for Analog mode, both ASSUMED. The ARM turns on the routine's waveshaper and a damping low-pass, and writes a time glide on the organ unit. 46 factory programs use the mode.
- **Decision:** `FirmwareFx::delay_analog_fw` (default off, not in `ALL`) replaces the engine model with those pieces. The 1025 entry shaper table is carried as a degree 7 fitted law.
- **Unit rate:** piano and organ units run at half the DSP frame rate (their delay filter words fit it within 2 ulp), so their poles are converted at that rate: 2.46 kHz (piano), 5.43 kHz (organ), and a 150 ms glide from the organ time word.
- **Why:** the words are captured per engine type and the law matches the table to 1.7e-6, so no firmware data enters the repository (D128).
- **Alternatives:** load the table at runtime from the update file (rejected: the law is exact to -115 dB and needs no file); remove the engine's `tanh` only (rejected: the firmware does saturate); flip the default (rejected: the FX bus scale is ASSUMED).
- **Correction (2026-12-22):** the low-pass state is cleared while Digital mode runs, as the identity damping words leave it. It was kept, and came back as a short transient.
- **Update (2026-12-22):** the unit rates used above are half the true ones: synth units run at 86,805 Hz, piano and organ units at 43,402 Hz ([fx-unit-rates](../research/fx-unit-rates.md)). The stage now converts with the true rates.
- **Impact:** `crates/nord-core/src/fx/{fw_delay_analog,fw_delay_line,delay,firmware_fx,firmware_fx_ports,mod}.rs`, `engine/mod.rs`, `render_opts.rs`, `tools/fx_delay_analog.py`, [effects-and-routing](../specs/effects-and-routing.md), [fx-delay-analog](../research/fx-delay-analog.md).
