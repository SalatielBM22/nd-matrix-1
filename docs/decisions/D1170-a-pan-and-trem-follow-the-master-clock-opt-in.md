### D1170. A-PAN and TREM follow the Master Clock in the firmware routine, opt-in (`--fx-mod1-clock`)

- **Status:** proposed 2026-12-22
- **Decided by:** task of the coordinating session (census ports, opt-in only); the repo owner reviews, no default flip.
- **Context:** census row 10: three factory programs have A-PAN or TREM with MST CLK. The load applied the clock to PUMP only, so they ran free at the stored rate. Under `kFx1ClkEnable` the ARM points their LFO position at the clock word and writes the PUMP's `N(v)` ([fx-mod-types](../research/fx-mod-types.md) s7.3).
- **Decision:** `FirmwareFx::mod1_clock` (default off, not in `ALL`). Program load keeps the stored division for types 0..3; under the switch, set before or after the load, the firmware stage reads the clock word with `N`.
- **Why:** the words and `N(v)` are captured from the ARM and both ports match the LLE with an external position. Where the word starts is ASSUMED, as for PUMP.
- **Alternatives:** follow the clock by default (rejected: defaults do not change without the owner); move the free running rate to the synced frequency (rejected: the phase would not be the clock word's); include WAH (left out: no factory program, its stage has its own phase path).
- **Impact:** `crates/nord-core/src/fx/{mod1_clock,fw_mod1,fw_autopan,modulation,firmware_fx}.rs`, `engine/program_fx.rs`, `render_opts.rs`, `tools/fx_mod1_clock.py`, [effects-and-routing](../specs/effects-and-routing.md).
