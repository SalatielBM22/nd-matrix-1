### D1243. The SHARC+ circular bounds of the multi-tap reverb are an opt-in

- **Status:** accepted 2026-12-22.
- **Decided by:** the repository owner (port the rule as a switch, default unchanged).
- **Context:** the native multi-tap reverb wraps its delay line index with an unsigned compare; a SHARC+ compares signed words (D1110), which changes the echo pattern audibly ([fx-rvbmulti-bounds](../research/fx-rvbmulti-bounds.md), D1238).
- **Decision:** `FirmwareFx::reverb_sharc_bounds` (`--fx-reverb-sharc-bounds`), off by default and not in `ALL`, selects the signed compare in that reverb only, with 0x40 words mapped past the line.
- **Why:** The index arithmetic is measured on the ADSP-21571 simulator and the port matches `sharc-fx --sharc-plus` word for word, but what the chip reads through the flagged addresses is not decidable there, so the default stays (D22) until the owner has listened or a capture settles it.
- **Alternatives:** make it the default now; keep only the research note.
- **Impact:** one branch in the FX core's index step (Leslie included, always off there), one more switch, two CSVs of fingerprints. No default render changes.
