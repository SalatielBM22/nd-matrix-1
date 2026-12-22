### D26. FX Mod 1: A-PAN and TREM use the firmware routines behind `FirmwareFx::mod1`

- **Status:** accepted 2026-11-14
- **Decided by:** Yuri Olive (PR for `feat/fx-delay-mod-types`; evidence [fx-mod-types](../research/fx-mod-types.md))
- **Context:** The engine models A-PAN and TREM as `sin` LFOs with an assumed `0.1 .. 15 Hz` rate. The firmware routines are `0x122D93` (A-PAN, `kFx1Type` 0, 1) and `0x122C39` (types 2, 3, earlier mislabelled all-pass); their instance words are in the FX image and the boot log.
- **Decision:** Model `0x122D93` (`tools/fx_model_apan.py`, bit identical to the oracle on 1000 scenarios plus per-instruction traces), port it as `FwAutoPan`, and wire it and the already verified `FwAllpass` (mix 0 = tremolo) through `fx/fw_mod1.rs` behind `FirmwareFx::mod1`. Default stays off.
- **Why:** 70 of 89 Mod 1 programs use these two types. The routines and parameter words are VERIFIED; what is not verified end to end is the rate in hertz (4 frames per call at the DSP frame rate) and the TREM role, so D22 keeps the switch opt-in.
- **Alternatives:** Flip the default (rejected: no hardware recording of the rate); tune the engine LFO range by ear (rejected: the firmware words are available).
- **Impact:** `ns4 render-patch --firmware-fx` and `FirmwareFx::ALL` change A-PAN and TREM programs (4 frame latency, firmware depth and rate); the default `render_hash` is unchanged.
