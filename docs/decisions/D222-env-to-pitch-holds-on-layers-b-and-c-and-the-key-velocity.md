### D222. Env To Pitch holds on layers B and C and the key velocity factor is `G / 128`; the opt-in uses it; no flip

- **Status:** accepted (opt-in only). **Decided by:** agent (research); default flip not decided.
- **Context:** D217 verified `48 * word * level` on layer A of 8 programs; layers B / C, Circus Box, Cinema Rise and the velocity term were open, and the velocity scaling was `ASSUMED` linear in the note velocity.
- **Decision:** (1) Layer `L` plays in slot `L`: strip `2 L`, common block `32 L`, chain `0xC118E + 62 (L >> 1) + (L & 1)`, record `0xC1F89 + 54 L`; the law is unchanged (held-level oracle on every sounding amount layer within 0.09 st; Cinema Rise A / B / C and Circus Box resolved). (2) With `kOscEnvVel` on the pitch scales by `G / 128` (`G` = key byte `g`, 128 at `g = 127`), VERIFIED on Wooden Queen with the bit patched (6 of 6 key bytes within 0.002 st); `SynthLayer::osc_env_fw_pitch` now uses `fw_velocity::filter_factor(key_byte(velocity))` instead of the linear velocity. (3) `tools/synth_osc_env_pitch.py` gets layer addressing and the subcommands `layers` and `velocity`; `trace` covers every layer.
- **Why:** [synth-osc-env-pitch](../research/synth-osc-env-pitch.md) s5: native opt-in within 0.12 st of the oracle at 12 of 12 times on Cinema Rise B and C; the velocity series equals `22.07 G / 128`.
- **Alternatives:** keep the linear velocity (off by 3x at velocity 40: `G / 128` = 0.09 against 0.31).
- **Impact:** opt-in only (`--synth-osc-env-morph`); default path unchanged. 13 layers in 9 programs have an amount (D217 said 14: miscount). Bounce Clav B and Lyle Lead J3 B are silent in the oracle voice record and stay unverified.
- **Open:** whether Lyle Lead J3 B and Bounce Clav B sound on hardware; audible A/B; the flip.
