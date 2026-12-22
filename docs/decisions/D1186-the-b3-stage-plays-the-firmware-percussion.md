### D1186. The B3 processor stage plays the firmware percussion

- **Status:** proposed 2026-12-22
- **Decided by:** task brief (close the B3 rows the firmware can answer); the repo owner reviews.
- **Context:** `--b3-processor on` played no percussion although `0x121E2B` makes it from the ARM words (D465).
- **Decision:** the stage writes the block of `perc_block` for the layer's settings, the window 2 words of the chosen harmonic and the gate `DM 0xB44C2` from the held keys; a key-down on an idle stage sets the envelope `DM 0xB44B4` to 1. Single trigger only. Opt-in as before; defaults and `render_hash` unchanged.
- **Why:** the processor then produces the partial, envelope and dry dip itself, with no fitted constant.
- **Alternatives:** keep the stage running while idle so the envelope charges by itself (rejected: the stage costs real time with no key held); add the native partial on top of the stage (rejected: a second model of what the processor already computes).
- **Impact:** `organ/b3_bass_stage.rs`, `b3_fw_stage.rs`, `b3_fw_keys.rs`, `b3_perc_fw.rs`. Poly percussion is not modelled.
