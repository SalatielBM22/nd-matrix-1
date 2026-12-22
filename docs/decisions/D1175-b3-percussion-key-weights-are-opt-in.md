### D1175. The B3 percussion key weights are read from the OS file, opt-in

- **Status:** accepted
- **Decided by:** agent, under the owner's ask to use the correct per-key percussion weight as an opt-in
- **Context:** the percussion partial took the 4' column of the drawbar rows; the ARM sends a separate word per key that the B3 processor reads (D465, [organ-percussion-key-weights](../research/organ-percussion-key-weights.md)).
- **Decision:** `--b3-percussion-weights on` reads the 128 x 2 table from `NS4_WAVE_TABLES`. Default off. The partial is silent where the ARM writes no window word.
- **Why:** the table is firmware data (D128), the default render must not change, and no hardware percussion clip can score it.
- **Alternatives:** fold it into `--b3-key-weights` (PR 1158 proposes making that the default, which would change percussion with it); use the committed captured tables in `b3_perc_fw.rs` (the task asks for a runtime read); refit the 4' column (the shapes differ).
- **Impact:** with the option, the 2nd and 3rd harmonic partial levels change per key; the absolute percussion level stays ASSUMED.
