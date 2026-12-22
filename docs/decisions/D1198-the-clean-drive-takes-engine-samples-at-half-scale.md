### D1198. The clean drive takes engine samples at half scale

- **Status:** accepted
- **Decided by:** Claude, under the owner's instruction to feed both FX chains the same signal and fix the gaps (2026-12-22)
- **Context:** `FirmwareFx::clean_drive` (opt-in, `--fx-clean-drive`) runs the ported drive routine, which clips, so its level depends on the scale of its input. That scale was ASSUMED to be 1. With the oracle's effects-off audio fed to the native racks ([fx-same-input](../research/fx-same-input.md)), scale 1 left the three heavy-drive factory programs 4.5 to 6.8 dB low.
- **Decision:** the stage multiplies its input by 0.5 and its output by 2. The switch stays off by default.
- **Why:** with 0.5 those programs are within 0.5, 0.2 and 1.7 dB, and the median absolute level gap of the 18 affected programs goes from 2.25 to 1.2 dB.
- **Alternatives:** keep 1 (leaves the gap); 0.35 (same median, worse mean); turn the switch on by default (changes the default sound, needs the owner, D22).
- **Impact:** only renders with `--fx-clean-drive`. EMPIRICAL: fitted on 18 programs and tied to the census level offset.
