### D50. FX Mod 1 RM, A-WAH, WAH and PUMP use the firmware routines behind `FirmwareFx::mod1`; boot words complete PHAS 1 and SPIN; CHOR delays are rescaled

- **Status:** accepted 2026-11-14
- **Decided by:** Yuri Olive (PR for `feat/fx-mod1-rest`; evidence [fx-mod-types](../research/fx-mod-types.md) s7, [fx-mod2-types](../research/fx-mod2-types.md) s8.3)
- **Context:** After D26 only A-PAN and TREM (70 of 89 Mod 1 programs) ran the firmware; RM, A-WAH, WAH and PUMP had routines named but no model, and PHAS 1, ENS and SPIN were ported without a stage because instance words were missing. CHOR kept its delays in DSP frames.
- **Decision:** (1) Model RM `0x1239D0`, A-WAH `0x123E9B`, WAH `0x123DD2` and PUMP `0x122D2C` with the committed listing to model to Rust pipeline (500/500 twice and per-instruction traces for each; new ops: `ashift`, `(uui)` multiply, integer `comp`, `gt` / `lt` / `le`), and wire them through `FwMod1Rest` (`fx/fw_mod1_rest.rs`) behind `FirmwareFx::mod1`: row, type words and the 11 sample laws as derived data (`tools/fx_mod1_laws.py`, `fw_mod1_data.rs`, `fx-mod1-rows.csv`), 2-frame latency, phase increments by `F / fs`. (2) Take the instance rows of PHAS 1, ENS and SPIN from the image under the **boot words** of the ARM (`tools/arm_bulk_tables.py capture`), wire PHAS 1 and SPIN, leave ENS on the engine (right output only). (3) Rescale the six CHOR delay and swing words by `fs / F`, capped at 250 frames.
- **Why:** The routines reproduce the oracle word for word; the boot log is the ARM's own word list, so the pointers, block counts and gains are not guessed. ENS would be wrong on the left channel.
- **Alternatives:** Hand-written ports of the four routines (rejected: D37 chose generated ports); wiring ENS with an assumed second voice (rejected); rescaling the ring size as well (rejected: the ring is a context word set by the ARM).
- **Impact:** `FirmwareFx::ALL` changes the 20 Mod 1 programs of RM, A-WAH, WAH, PUMP and the PHAS 1 and SPIN programs (2 to 4 frames of latency); `DEFAULT` and `render_hash` are unchanged. OQ21 keeps: ENS left voice, hardware clips, the 2-frame versus 4-frame call of the A-PAN / TREM stages on the piano unit, the PUMP Master Clock counter.
Ladder24 filter modelled wired opt-in strip chain

`feat/synth-stages-rest-9`; [synth-stage-models-9](../research/synth-stage-models-9.md))
`kFltType = 2` (`Ladder24`, 68 442 filter layers) maps `0x12549D`, last filter model; approximated it four-pole low pass `Lp4` (ASSUMED).
Port (`synth/fw_ladder.rs`, `FwFilterType::Ladder`) select it `Ladder24` strip chain when `strip_stages` (`--synth-stages`) on; `FilterEngine::Firmware` strip chain keeps `Lp4`. panel cutoff reaches table position whose section pole equals `exp(-2 atan R)`.
equals (1840 1840), verified; strip position law (the reads log-frequency position, other tangent coefficient `R`), hence ASSUMED opt-in per D22.
Keep `Lp4` `Ladder24` different shape resonance); feed `R` straight position table runs 8 Hz 28 kHz over `0..0.95`, 6 kHz play near 400 Hz); make default outside `--synth-stages` (rejected until cutoff 2 traced).
Ladder24 layers change sound strip chain oscillators (the default `SynthLayer::new`, off `legacy_all`); test `strip_filter_matches_the_firmware_engine_when_the_cutoff_is_in_range` now pins `Lp24`. OQ22 narrows.
