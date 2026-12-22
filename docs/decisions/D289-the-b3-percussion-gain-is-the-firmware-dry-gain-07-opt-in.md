### D289. The B3 percussion gain is the firmware dry gain 0.7, opt-in; the block ratios are not wired

- **Status:** proposed 2026-12-05
- **Decided by:** task brief of the coordinating session; the default flip needs the repo owner
- **Context:** The oracle render of [organ-percussion-oracle](../research/organ-percussion-oracle.md) shows that the B3 processor `0x121E2B` ignores the percussion block, key weight and carrier; enabling the percussion scales its output by exactly 0.700000 (`DM 0xB44C0`), for Normal and Soft, constant while enabled. The native model dips 0.708 for Normal only while the envelope sounds.
- **Decision:** `--b3-percussion-gain on` (`OrganLayer::set_percussion_fw_gain`, `organ/percussion_fw_gain.rs`) applies 0.7 while the percussion is enabled on B3 layers; the default keeps the legacy dip. Native decay times and gains stay `ASSUMED` (the roles of `0xB44B8..0xB44BE` and the 3rd harmonic item are not confirmed).
- **Why:** it is the one percussion effect the firmware processor verifiably has; the other ratios have no consumer in the replayed chain.
- **Alternatives:** wire the 6.0x pole step and the soft / fast levels (rejected: no oracle effect, would swap one `ASSUMED` law for another); flip the default now (rejected: no hardware clip, owner decision).
- **Impact:** `organ/{percussion_fw_gain,drawbar_sum,b3_weights}.rs`, `render_opts.rs`, `organ/b3_bass_fw/perc_oracle.rs`, [organ-engine](../specs/organ-engine.md) 3.1.10, OQ19, ROADMAP.
