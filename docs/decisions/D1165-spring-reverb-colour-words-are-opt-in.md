### D1165. The Spring reverb colour words are opt-in (`--fx-spring-color`)

- **Status:** proposed 2026-12-22
- **Decided by:** task of the coordinating session (port the remaining FX, always opt-in); the repo owner reviews, no default flip.
- **Context:** the firmware Spring reverbs (`kRvbType` 0, 1) are the default, but ran the Normal words for every `kRvbColor`. The ARM writes `c[12..=16]` (and `c[-11]` for type 1 Bright) for Dark and Bright. Up to 14 factory programs use one of them.
- **Decision:** `FirmwareFx::spring_color` (default off, not in `ALL`) writes those words into the running instance.
- **Why:** the words are captured on three units and the port equals the oracle word for word; the change is audible (4 to 12 kHz by -6.5 to +11 dB), so a default flip needs the D22 / D136 guard and the owner.
- **Alternatives:** wire it into the default (rejected: defaults change only on the owner's word); apply the engine FDN's damping law to the firmware routine (rejected: the firmware has its own words).
- **Impact:** `crates/nord-core/src/fx/{firmware_fx,firmware_fx_ports,fw_reverb,fw_rvb_core,fw_rvb_words,reverb}.rs`, `render_opts.rs`, `tools/{fx_rvbcore_gen,fx_rvbcore_golden}.py`, [effects-and-routing](../specs/effects-and-routing.md), [fx-reverb-spring-color](../research/fx-reverb-spring-color.md).
