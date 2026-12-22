### D52. The Ladder24 filter stage is modelled and wired opt-in under the strip chain

- **Status:** accepted 2026-11-14
- **Decided by:** Yuri Olive (PR for `feat/synth-stages-rest-9`; evidence [synth-stage-models-9](../research/synth-stage-models-9.md))
- **Context:** `kFltType = 2` (`Ladder24`, 68 of 442 filter layers) maps to `0x12549D`, the last filter stage without a model; the Rust engine approximated it with the four-pole low pass `Lp4` (ASSUMED).
- **Decision:** Port the stage (`synth/fw_ladder.rs`, `FwFilterType::Ladder`) and select it for `Ladder24` in the strip chain when `strip_stages` (`--synth-stages`) is on; `FilterEngine::Firmware` without the strip chain keeps `Lp4`. The panel cutoff reaches the stage as the table position whose section pole equals `exp(-2 atan R)`.
- **Why:** The stage equals the oracle word for word (1840 of 1840), so the DSP is verified; only the strip word to position law is not (the stage reads a log-frequency position, the other stages the tangent coefficient `R`), hence ASSUMED and opt-in per D22.
- **Alternatives:** Keep `Lp4` for `Ladder24` (rejected: different shape and resonance); feed `R` straight to the position word (rejected: the table runs 8 Hz to 28 kHz over `0..0.95`, so 6 kHz would play near 400 Hz); make the stage the default outside `--synth-stages` (rejected until the ARM cutoff word for type 2 is traced).
- **Impact:** Ladder24 layers change sound under the firmware strip chain with stage oscillators (the default of `SynthLayer::new`, off in `legacy_all`); the test `strip_filter_matches_the_firmware_engine_when_the_cutoff_is_in_range` now pins `Lp24`. OQ22 narrows.
D49. layer mode flag Reverb GLOBAL; verified exposed opt-in; level defaults stay

`feat/organ-k-derivation`; [piano-receiver-scale](../research/piano-receiver-scale.md) s6, `tools/arm_master_level.py modes`)
D48 left layer mode flag `[mixer + scene + 0x5B8]` FX bus scale cells (2.5, 3.25, 0.25) open candidates 13.4 dB between organ `K 2.8` piano reading, plus source volume sender.
(1) Record flag Reverb GLOBAL state (`0xC010E36C`, edit id `0x1B9`) sender's slot map: Reverb GLOBAL organ 1.6 (PNO words), piano 1.0 (SMP stream rows), synth 1.0; on piano 2.5 synth 3.25; cells 1.3, 1.14, 0.25 are reachable from layer slots (`layer_scale_cell`). (2) Add verified opt-in: `--organ-level chain` (`OutputLevel::Chain`, `1.6 * 0.3732 0.597`) `--firmware-piano-chain` (`PianoLayer::receiver_chain_scale`, `4 G 0.7464`). (3) every default, `K 2.8` `render_hash`.
cells cannot close gap (they apply global reverb). clips are 14 15 dB (B3, Vox) 10 12 dB (Velvet Grand) on same video, verified end end (D22).
Lower `K` 1.75 apply 1.6 same 25 dB piano / organ spread remains clips decide sum, words); flip piano 0.7464 +10 dB on Velvet Grand clip).
Two new switches (CLI, `FirmwareOptions`, GUI Firmware bar); defaults, GUI defaults `render_hash` unchanged. OQ20 OQ24 narrow: flag cells are resolved; open are 25 dB spread, rows `0..4` `0xB2FF0` family writers, White Grand / DSoundman clips chain.
