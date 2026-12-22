### D1198a. The clean drive is on by default

- **Status:** accepted 2026-12-22
- **Decided by:** the owner, in the session that opened PR #1198 ("Make clean drive default")
- **Context:** With the amp off, `LP24` or `HP24`, the engine drove the signal with `tanh` ahead of the EQ, and three heavy-drive factory programs came out 5.1 to 14.4 dB louder than the oracle with the same input ([fx-same-input](../research/fx-same-input.md)). The ported firmware routine with the D1198 input scale brings them within 1.7 dB.
- **Decision:** `FirmwareFx::clean_drive` is on in `ALL`, `PARITY` and `DEFAULT`. `--legacy-clean-drive` restores the `tanh` drive; `--legacy-fx-ports` and `--legacy-all` do too.
- **Why:** The owner's call. The routine is VERIFIED against the oracle at its own scale, and it removes the largest fault of the same-signal comparison.
- **Alternatives:** stay opt-in until the input scale is measured (Claude's recommendation, not taken).
- **Impact:** The default sound changes for programs with amp drive up and no amp model (factory: 40 with the amp off, 2 with `LP24`), and organ layers on `To Rotary`. The input scale is EMPIRICAL, so D22 condition 2 is not met and no hardware clip was compared; this flip rests on the owner's approval. `Time Warp Saw` moves further from the oracle (-11.3 to -15.4 dB). Latency of one unit block while the drive is up. On Linux `render_hash` goes from `3e2d1bbafe24058e...` to `4701b41ea1927d0c0b7fdd5d02867389dd63754132bc58e092984fe2903cfe03`; only the `fx` golden segment moves (RMS 0.2115 to 0.1890), and with the switch off it matches the old fingerprint. The exact SHA-256 values were not re-run on Windows.
