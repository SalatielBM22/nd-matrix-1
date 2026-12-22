### D1140. Amp EQ and compressor can run at the DSP frame rate (`--fx-eq-comp-rate`)

- **Status:** proposed 2026-12-22
- **Decided by:** task of the coordinating session (port or correct the remaining FX, always opt-in); the repo owner reviews, no default flip.
- **Context:** the tone stack `0x1243F4` and the compressor words carry no sample rate and run once per DSP frame (43,402.34 Hz). The chain ran both once per 48 kHz frame: EQ response 1.106 times higher in Hz, attack and release as much faster. 232 and 115 factory programs use them.
- **Decision:** `FirmwareFx::eq_comp_rate` (default off, not in `ALL`) runs both behind a third `RateMatch`, as the amp (D180) and reverb (D410) stages do.
- **Why:** it reuses the converter already in the chain and needs no new word or table. At 48 kHz a +15 dB mid is 0.005 dB from the frame-rate response (1.17 dB without) and the compressor release matches (1148 ms, 1040 ms without).
- **Alternatives:** recompute the words for 48 kHz (rejected: not the firmware's words, and the recurrence has no closed design law); run the whole chain at `F` (`CANON_RATE_HZ`, D329: changes every render).
- **Impact:** `crates/nord-core/src/fx/{amp_tone,amp_eq,mod,firmware_fx,firmware_fx_ports}.rs`, `render_opts.rs`, [effects-and-routing](../specs/effects-and-routing.md). About 0.8 ms more latency per layer when on.
