### D1223. The delay feedback `CHOR` follows the firmware wiring as an opt-in

- **Status:** proposed
- **Decided by:** open (owner)
- **Context:** the engine runs its own chorus on the delay repeats, inside the loop. The firmware installs the Mod 2 chorus as a second stage after the delay, on the same buffer ([fx-delay-chorus](../research/fx-delay-chorus.md)).
- **Decision:** `FirmwareFx::delay_fb_chorus` (`--fx-delay-fb-chorus`) runs the ported Mod 2 chorus on the whole delay output, with the settings the ARM writes. It stays off by default, and out of `ALL`, until a hardware recording shows that the dry note is coloured.
- **Why:** the words are identical to the Mod 2 chorus and the oracle shows the wiring. But colouring the dry note is audible on 21 factory programs and contradicts the reading of the manual that effects build up with each tap.
- **Alternatives:** (a) make it the default now: rejected, an emulation gap would be audible on every note. (b) Put the firmware chorus inside the engine's loop: rejected, no source says the firmware does that. (c) Keep only the research note: rejected, the port is small and lets the recording be compared with both.
- **Impact:** none on default renders (`render_hash` unchanged). One new stage per chain, allocated with the other firmware stages.
