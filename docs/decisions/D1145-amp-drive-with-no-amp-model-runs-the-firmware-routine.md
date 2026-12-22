### D1145. Amp drive with no amp model runs the firmware routine, opt-in (`--fx-clean-drive`)

- **Status:** proposed 2026-12-22
- **Decided by:** task of the coordinating session (port by program count, always opt-in); the repo owner reviews, no default flip.
- **Context:** with the amp off, `LP24` or `HP24` the engine ran `tanh((1 + 4 d) x)` ahead of the Amp EQ. The ARM installs `0x12500A` after the EQ (and after the `LP24` pair). 40 factory programs have drive with the amp off, 2 with `LP24` / `HP24`.
- **Decision:** `FirmwareFx::clean_drive` (default off, not in `ALL`) replaces the `tanh` on those amp types with a port of the routine, after the EQ, behind the FX rate match when that is on.
- **Why:** the port matches the oracle to 2.0e-7 full scale and needs no new tables; at drive 0 it is the identity.
- **Alternatives:** flip the default (rejected: the input scale is ASSUMED and the level differs from the engine by up to 22 dB); cover `To Rotary` too (rejected: only the organ unit runs the drive there, and the chain cannot tell organ and piano layers apart).
- **Impact:** `crates/nord-core/src/fx/{fw_clean_drive,fw_clean_drive_stage,amp_eq,amp_tone,firmware_fx,firmware_fx_ports,fw_rate_match,mod}.rs`, `render_opts.rs`, `tools/fx_clean_drive.py`, [effects-and-routing](../specs/effects-and-routing.md), [fx-clean-drive](../research/fx-clean-drive.md). Narrows [D1096](D1096-amp-type-7-to-rotary-gets-an-opt-in-drive-bypass.md) to synth and piano layers.
