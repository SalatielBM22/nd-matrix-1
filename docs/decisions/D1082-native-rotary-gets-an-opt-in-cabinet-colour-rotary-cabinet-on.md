### D1082. Native rotary gets an opt-in cabinet colour (`--rotary-cabinet on`); the default render does not move

- **Status:** proposed 2026-12-22
- **Decided by:** task of the coordinating session (owner approved opt-in organ output path work); the repo owner reviews, no default flip.
- **Context:** D356 measured the native rotary 8.1 / 9.8 dB dark in 2 to 8 kHz and 13.7 dB bright in 8 to 16 kHz against the oracle Leslie with the 402-tap FIR0 cabinet.
- **Decision:** `organ/rotary_cabinet.rs`: a per channel high shelf (600 Hz, +12 dB) and a 4-pole low-pass (5 kHz, Q 0.55) after the native rotary mix, switched by `OrganLayer::rotary_cabinet` (`--rotary-cabinet on|off`, default off). Constants EMPIRICAL, fitted to the five band levels of the slow and fast `fw_adv_tail` rows; residual at most 3.2 dB per band, peak 3 dB hotter than the oracle ([organ-rotary-cabinet](../research/organ-rotary-cabinet.md)).
- **Why:** closes the band-level gap without local firmware data; the firmware tail needs the user's update file (D128).
- **Alternatives:** fit the 402-tap response as an FIR (rejected: would commit derived firmware tables, D20/D128); change the native rotary default (rejected: D22, D136); leave only the D306 tail (kept as the exact route).
- **Impact:** `crates/nord-core/src/organ/{rotary_cabinet,rotary,mod}.rs`, `render_opts.rs`, `render_opts_ports_tests.rs`, `leslie_amp_compare` (`NS4_CAB=on`), [organ-rotary-cabinet](../research/organ-rotary-cabinet.md), [organ-engine](../specs/organ-engine.md) s4, OQ42.
