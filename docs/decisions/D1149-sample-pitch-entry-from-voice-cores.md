### D1149. The Sample pitch entry `e` comes from the voice cores; the LLE link is opt-in

- **Status:** accepted
- **Decided by:** agent, within the task's bounds (identify the writer, keep the default sound unchanged)
- **Context:** `--sample-pitch fw` (D65) stood on a fitted entry because no writer of `DM(0x9354A + voice)` was known (OQ22). The writer is the three synth voice cores, received by the SY's serial port 3 DMA, and one SY interrupt renders two frames ([sy-pitch-sport3](../research/sy-pitch-sport3.md)).
- **Decision:**
  1. `sinc::step_join::entry_for_key` is `FPACK(pitch_word(key))`; the native `--sample-pitch fw` uses it and stays opt-in.
  2. The LLE models the receive and one SY interrupt per pass behind `lle_engine_run --sy-pitch-link`.
  3. The fitted value stays as `standin_entry_for_key` for the runs with two interrupts per pass.
- **Why:** The entry is verified bit for bit against the voice cores. Making one interrupt per pass the default would move every SY digest and golden, which is its own change.
- **Alternatives:** Make the link the default now (rejected: re-baseline needed, and the pin assignment is EMPIRICAL). Feed the real entry with two interrupts per pass (rejected: a sample would play an octave high).
- **Impact:** Default output unchanged. Default LLE runs still run the SY interrupt twice per pass, so per-interrupt slewing runs twice as fast as the hardware reading. Item 2 and this sentence are superseded by [D1213](D1213-sy-once-per-pass-and-pitch-link-by-default.md).
