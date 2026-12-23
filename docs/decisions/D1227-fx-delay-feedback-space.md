### D1227. The delay feedback `SPACE` follows the firmware stage as an opt-in

- **Status:** proposed
- **Decided by:** open (owner)
- **Context:** the engine runs two all-passes of its own on the delay repeats, inside the loop. The firmware installs four all-passes per channel as a second stage after the delay, on the same buffer ([fx-delay-space](../research/fx-delay-space.md)).
- **Decision:** `FirmwareFx::delay_fb_space` (`--fx-delay-fb-space`) runs that stage on the whole delay output. It stays off by default, and out of `ALL`, until a hardware recording shows that the dry note is diffused.
- **Why:** the constants are the ARM's words and the structure matches the routine on the oracle. But diffusing the dry note is audible on 22 factory programs, and with the variation no clean dry note is left.
- **Alternatives:** (a) make it the default now: rejected, an emulation gap would be audible on every note. (b) Put the firmware all-passes inside the engine's loop: rejected, no source says the firmware does that.
- **Impact:** none on default renders (`render_hash` unchanged). One more small stage per chain, allocated with the other firmware stages.
