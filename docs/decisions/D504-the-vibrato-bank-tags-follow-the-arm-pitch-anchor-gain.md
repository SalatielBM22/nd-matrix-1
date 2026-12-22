### D504. The vibrato bank tags follow the ARM: pitch anchor, gain conversion and enable link are VERIFIED

- **Status:** accepted (renumber on merge).
- **Decided by:** research task.
- **Context:** `vibrato_bank.rs` and `vibrato_link.rs` carried ASSUMED tags that later work (weights, frame rate, bulk tables) had answered.
- **Decision:** Upgrade wheel 0 = MIDI 24, A4 = 440 (firmware -0.35 cent), `raw / 2^23`, the detune as the vibrato/chorus switch and level = enable byte. Fine Tune value mapping and the B3 scanner stay ASSUMED. No constant changes.
- **Why:** Each upgrade has a cited word or instruction; the two left have none.
- **Alternatives:** Move A4 to the firmware's -0.35 cent (rejected: below the tune-table step and changes the default).
- **Impact:** Doc comments and two tests. Default render unchanged.
- **Update 2026-12-22:** Fine Tune is `VERIFIED` (value = cents, `tools/arm_fine_tune.py`). The earlier "0.5 cent per unit" reading took the divide by 50 for a divide by 100.
