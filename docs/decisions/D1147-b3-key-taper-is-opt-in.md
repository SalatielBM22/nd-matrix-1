### D1147. The B3 key taper is read from the OS file, opt-in

- **Status:** superseded by [D1158](D1158-b3-key-taper-default-with-the-os-file.md) (the default): the taper is on whenever the OS update file is readable, `--b3-key-weights off` keeps the captured weights.
- **Decided by:** agent, under the owner's ask to settle ASSUMED organ values the firmware can answer
- **Context:** the B3 weights of 2 2/3' to 1' reused the 4' column; the ARM holds a table with all nine footages ([organ-key-taper](../research/organ-key-taper.md)).
- **Decision:** `--b3-key-weights on` reads it from `NS4_WAVE_TABLES`. Default off.
- **Why:** the table is firmware data (D128) and the default render must not change.
- **Alternatives:** commit the table (not allowed); replace the ratios with refitted ones (the columns have different shapes).
- **Impact:** with the option, every key and footage uses the firmware weight; percussion does not.
