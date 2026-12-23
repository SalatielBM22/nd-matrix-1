### D1244. The delay feedback `VIBE` follows the firmware stage as an opt-in

- **Status:** proposed
- **Decided by:** open (owner)
- **Context:** the engine plays `VIBE` as a modulated delay on the repeats, inside the loop, with an ASSUMED rate and depth. The firmware installs three swept all-passes per channel as a second stage after the delay, on the same buffer ([fx-delay-vibe](../research/fx-delay-vibe.md)).
- **Decision:** `FirmwareFx::delay_fb_vibe` (`--fx-delay-fb-vibe`) runs that stage on the whole delay output. It stays off by default, and out of `ALL`, until a hardware recording shows that the dry note is swept.
- **Why:** the words are the ARM's and the boot script's, and the structure matches the routine on the oracle. But sweeping the dry note is audible on 11 factory programs.
- **Alternatives:** (a) make it the default now: rejected, an emulation gap would be audible on every note. (b) Put the firmware all-passes inside the engine's loop: rejected, no source says the firmware does that. (c) Swap types 4 and 5 to fit the spec's reading of the manual: rejected, the words are explicit.
- **Impact:** none on default renders (`render_hash` unchanged). The stage is fixed size, inline in each chain.
