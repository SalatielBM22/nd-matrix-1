### D1189. The percussion weights option follows the processor path response

- **Status:** proposed 2026-12-22
- **Decided by:** task brief (close the B3 rows the firmware can answer); the repo owner reviews.
- **Context:** `--b3-percussion-weights on` (D1175) replaces the 4' weight by the firmware percussion weight inside the dry sum. The processor's percussion path has a response per ring word and skips the dry gain.
- **Decision:** with the option on, the partial is `W_perc x R(k) x A'(k)` times the firmware level words, added outside the dry dip. `R` is committed as 79 measured ratios. Off (default) and `render_hash` are unchanged.
- **Why:** it is within 0.64 dB of the bit exact stage (with the firmware envelope), against errors of -12 to +13 dB from the missing response.
- **Alternatives:** a second option next to D1175's (rejected: the weight alone is not a useful state); compute `R` at setup by running the processor (rejected: it needs the machine and seconds of run time for numbers that do not change within an OS version).
- **Impact:** `organ/b3_perc_response.rs`, `b3_weights.rs`, `b3_perc_weights.rs`. `R` was measured on OS v1.66; on v1.68 it is ASSUMED equal.
