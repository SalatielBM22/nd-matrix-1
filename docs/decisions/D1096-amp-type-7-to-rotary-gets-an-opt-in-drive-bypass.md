### D1096. Amp type 7 To Rotary gets an opt-in drive bypass (`--fx-to-rotary-bypass`)

- **Status:** proposed 2026-12-22
- **Decided by:** overnight task of the coordinating session (owner approved opt-in organ output path work); the repo owner reviews, no default flip.
- **Context:** D356 measured the native `To Rotary` amp raising the level by 9.19 dB when the drive goes from 0 to 0.5. The firmware type switch installs no drive stage for type 7 (`type_for(ToRotary) == None`, D148, D195).
- **Decision:** `FirmwareFx::to_rotary_no_drive` (`--fx-to-rotary-bypass`, default off) skips the engine tube drive on a layer whose amp is `To Rotary`. Run: drive 0.5 reads -22.81 dB RMS, equal to drive 0 (default -13.62 dB), [fx-to-rotary-bypass](../research/fx-to-rotary-bypass.md).
- **Why:** the firmware evidence has no drive stage for type 7; the flag removes a jump the evidence does not support, with one gate and no new constants.
- **Alternatives:** change the default (rejected: D22, D136, and the hardware drive knob under type 7 is unconfirmed, ASSUMED); model a rotary-side drive (rejected: the rotary already has `rotary_drive`).
- **Impact:** `crates/nord-core/src/fx/{amp_eq,firmware_fx,firmware_fx_ports}.rs`, `render_opts.rs`, `leslie_amp_compare` (`NS4_TR=bypass`), [effects-and-routing](../specs/effects-and-routing.md), OQ42.
