### D486. The firmware ping-pong matrix is opt-in

- **Status:** proposed 2026-12-22 (renumber on merge). No default change.
- **Context:** The engine scales both crossings by the feedback; the ARM writes `lr = 1` and `rl = fb` (s2).
- **Decision:** `FirmwareFx::delay_ping_pong` (`--fx-delay-ping-pong`) uses the ARM's matrix on ping-pong programs. On an Analog delay the engine's `tanh(1.15 x)` drive then applies only to the pass scaled by the feedback (the unity crossing uses `tanh(x)`), so the repeats fade up to the same feedback as without ping-pong (ASSUMED).
- **Why:** Words VERIFIED on the ARM, null 7.7e-8 against the oracle sends.
- **Alternatives:** Flip directly (rejected: D22, no default change here).
- **Impact:** `fx/delay.rs`. Flip proposed: 80 factory renders change, median 0.10 dB, max 2.84 dB, one program newly clips ([fx-delay-feedback-words](../research/fx-delay-feedback-words.md) s7).
