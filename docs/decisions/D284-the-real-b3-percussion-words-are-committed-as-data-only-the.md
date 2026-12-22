### D284. The real B3 percussion words are committed as data only; the native percussion constants stay `ASSUMED`

- **Status:** accepted 2026-12-05
- **Decided by:** task brief of the repo owner (ROADMAP "Percussion path")
- **Context:** The real ARM key-down of the organ (`0xC00BF890`) with `kB3PercEnable` on sends a per-key weight, a voice record and `DM 0xB44CB`; speed and level only change the block `DM 0xB44B6..` ([organ-percussion-path](../research/organ-percussion-path.md)). The measured ratios (fast pole step 6.0x slow, soft -12.75 dB, fast +3.2 dB) differ from the native `tau` 0.18 / 0.55 s and gains 0.12 / 0.06, but the audible role of the words is not confirmed by an oracle render.
- **Decision:** `organ/b3_perc_fw.rs` holds the VERIFIED key weight table (79 keys), the carrier, the ring fold and the coefficient block, tested against the CSV; it is not wired. No native constant and no default changes.
- **Why:** the words are exact, their effect on the output is not; wiring them would swap one `ASSUMED` model for another.
- **Alternatives:** wire an opt-in flag now (rejected: no oracle yet to choose the decay time); change the native constants to the ratios (rejected: same).
- **Impact:** `crates/nord-core/src/organ/b3_perc_fw.rs`, `tools/arm_organ_perc.py`, [organ-engine](../specs/organ-engine.md) 3.1.10, OQ19.
