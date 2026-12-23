### D1213. The LLE runs the SY once per pass and links the voice cores to its pitch table by default

- **Status:** accepted
- **Decided by:** owner (2026-12-22, "Start the default flip"; D136 and D22 ask for the owner's OK to flip a default). The pacing and opt-out choices are the agent's, within the plan of bean `ns4-sy1i`.
- **Context:** One SY audio interrupt renders two output frames, and the voice cores send its pitch table over the serial port 3 (D1149, [sy-pitch-sport3](../research/sy-pitch-sport3.md)). The LLE ran the SY twice per pass with no link, and a fitted entry at half the real value hid it in pitch.
- **Decision:**
  1. The SY takes one interrupt per pass and both frames are tapped. The SMP keeps two.
  2. ARM pacing and the end of the boot burst are counted per pass: the SY takes 2 pairs per interrupt and leaves the burst at feed 100 (D275 and D283 counted interrupts).
  3. The engine installs the pitch link whenever `sy`, `pno2`, `org1` and `org2` are loaded. The flag `--sy-pitch-link` is removed. This supersedes item 2 of D1149.
  4. Without the link the sample stand-in writes `FPACK(pitch_word(key))`.
  5. `--legacy-sy-two-isrs` (`NS4_LLE_LEGACY_SY_TWO_ISRS=1`) restores the previous run.
- **Why:** The LLE is the oracle, so its default has to run the SY at the hardware rate. Two pairs per interrupt keep the ARM messages arriving when they did: on ten SAMPLE programs the first sound is one pass earlier, against eight passes later with one pair. The link also carries what the voice core does to the pitch (layer octave, every sample layer), and with one interrupt the firmware routing no longer drops every other SY frame ([sy-pitch-sport3](../research/sy-pitch-sport3.md) section 8).
- **Alternatives:** One pair per interrupt (rejected: notes start 18 frames late). Keep the flip opt-in (rejected: the default oracle stays at twice the SY rate and its firmware routing loses half the SY stream). Flip the SMP too (not checked on the oracle). Change `sharc-live`'s `--isrs` default (left at 2: its probe scripts have recorded results).
- **Impact:** SY digests and golden pins change; the pin fingerprint carries the new default for scenarios that load the SY. Sample output changes on the firmware routing and for programs with a layer octave or several sample layers. Envelope timing was not verified against the oracle, and the real ARM pair rate per interrupt stays ASSUMED.
