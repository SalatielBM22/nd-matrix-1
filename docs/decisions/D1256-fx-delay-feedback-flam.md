### D1256. The delay feedback `FLAM` follows the firmware stage as an opt-in

- **Status:** proposed
- **Decided by:** open (owner)
- **Context:** the engine plays `FLAM` as a right channel offset of 20 ms (40 ms) on the repeats, inside the loop (ASSUMED). The firmware installs a second stage after the delay that makes the first channel of the whole output late by 41.4 ms (82.7 ms) ([fx-delay-flam](../research/fx-delay-flam.md)).
- **Decision:** `FirmwareFx::delay_fb_flam` (`--fx-delay-fb-flam`) runs that stage with the firmware's times. It stays off by default, and out of `ALL`, until a hardware recording settles the time and the channel (OQ92).
- **Why:** the words are the boot script's and the ARM's, and the model matches the routine on the oracle. But the times are twice the named ones, and the stage delays one channel of the dry note, which is audible on 11 factory programs.
- **Alternatives:** (a) make it the default now: rejected, an emulation gap would be audible on every note. (b) Halve the times to match the names: rejected, no source in the firmware gives them. (c) Delay the right channel, as the manual says: rejected, the words are explicit.
- **Impact:** none on default renders (`render_hash` unchanged). One line per chain, allocated with the other firmware stages.
