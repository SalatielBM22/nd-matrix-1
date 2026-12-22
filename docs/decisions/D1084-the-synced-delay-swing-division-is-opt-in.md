### D1084. The firmware swing divisions on the engine's synced delay are opt-in

- **Status:** accepted.
- **Decided by:** effect `ASSUMED` audit task.
- **Context:** `DELAY_SYNC_BEATS` uses `8/7`, `4/7`, `2/7` beats for the three swing divisions; the ARM ratio table (`fx-delay-tempo.md`) gives 1.16, 0.58, 0.29. Program loaded delays already play the ARM values (`FirmwareFx::delay_time`, on by default); a delay synced without a `kDlyRateClkDiv` value (set from the panel on a fresh layer) plays the placeholders.
- **Decision:** `FirmwareFx::delay_swing` (`--fx-delay-swing`, off by default) makes the engine path use the ARM values. `DELAY_SYNC_BEATS` is unchanged.
- **Why:** The change is audible (1.5 % longer), so the default does not move without the owner's approval.
- **Alternatives:** Edit the table (rejected: changes the default and the values hosts read back).
- **Impact:** One switch. Default render unchanged.
