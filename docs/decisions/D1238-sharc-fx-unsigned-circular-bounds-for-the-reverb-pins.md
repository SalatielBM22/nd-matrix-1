### D1238. `sharc-fx` keeps the unsigned circular bounds for the multi-tap reverb pins

- **Status:** accepted 2026-12-22.
- **Decided by:** task from the repository owner (make the oracle reproduce the reverb pins again).
- **Context:** `sharc-fx` returned a silent multi-tap reverb since D1160, because it ran the SHARC+ image with the 214xx rule. The committed fingerprints match neither that rule nor the SHARC+ one (D1110), only the unsigned 32-bit bounds of the model before D1110.
- **Decision:** `Core::cb_unsigned32` (`sharc-fx --cb-unsigned32`), off by default, selects those bounds. Only the multi-tap reverb tools pass it.
- **Why:** The native port is pinned to these fingerprints, and porting the SHARC+ rule changes the default reverb audibly, which is the owner's call (D22). What the chip reads through the flagged tap addresses is not decidable on the simulator.
- **Alternatives:** run `sharc-fx` as SHARC+ and re-take the pins together with the port; revert D1160 (it is measured on the ADSP-21489).
- **Impact:** `nord-sharc` interpreter, `sharc-fx`, two FX tools. No render changes. The port's parity claim holds against the unsigned rule only ([fx-rvbmulti-bounds](../research/fx-rvbmulti-bounds.md)).
