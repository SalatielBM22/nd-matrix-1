### D503. Click Level High is a weight curve in the firmware; the default +6 dB burst stays ASSUMED

- **Status:** accepted (renumber on merge).
- **Decided by:** research task.
- **Context:** `engine/settings.rs` doubles the native noise burst for High. The ARM's High resends every B3 weight through a curve of 0 to -5.81 dB and changes nothing else in a key-down.
- **Decision:** With `--b3-wheel-law on`, High uses the curve and the burst stays at Normal level. Without it the default is unchanged and its comment says the +6 dB is not firmware behaviour.
- **Why:** Changing the default render needs hardware evidence (D22); the burst itself has no firmware counterpart to replace it.
- **Alternatives:** Set `click_scale` to 1.0 by default (rejected: changes the default); remove the burst (rejected: D345 keeps it pending audio).
- **Impact:** `keyclick.rs`, `engine/settings.rs`, research s3 and s4.
