### D465. The B3 percussion law is read by `0x121E2B`; opt-in `--b3-percussion-envelope`

- **Status:** proposed 2026-12-21 (renumber on merge). No default changes.
- **Decided by:** task brief (ROADMAP percussion item); a default flip needs the repo owner.
- **Context:** D289 found the B3 processor ignoring the percussion block, so its roles stayed `ASSUMED`. Its oracle never held the gate `DM 0xB44C2` positive, so the envelope `DM 0xB44B4` was 0. With a charged envelope the processor reads the block and the partial follows it ([organ-percussion-consumer](../research/organ-percussion-consumer.md)).
- **Decision:** `--b3-percussion-envelope on` (`OrganLayer::set_percussion_fw_env`, `organ/percussion_fw_env.rs`) replaces, on B3 layers with single-trigger percussion, the exponential decay by the firmware affine law with recharge, the soft / fast gains by the firmware ratios, and the envelope-following drawbar dip by the constant 0.7 of D289. Default off.
- **Why:** the law reproduces the firmware state (max error 6e-4 over 50,000 frames) and the legacy shape, soft level and fast level differ from it.
- **Alternatives:** flip the default (rejected: no hardware clip, D22); a fitted exponential (rejected: the curve reaches silence, an exponential does not); apply it to Poly percussion (rejected: not measured).
- **Impact:** `organ/{percussion_fw_env,drawbar_sum,b3_weights,mod}.rs`, `render_opts.rs`, `parity_variants.rs`, `b3_bass_fw/perc_env_oracle.rs`, [organ-engine](../specs/organ-engine.md) 3.1.10, OQ19, ROADMAP.
