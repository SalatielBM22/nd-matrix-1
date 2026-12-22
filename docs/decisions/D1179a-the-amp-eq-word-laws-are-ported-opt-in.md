### D1179a. The Amp EQ word laws are ported opt-in (`--eq-word-laws`)

- **Status:** proposed 2026-12-22. No default changes.
- **Decided by:** pending owner (task from the coordinating session; evidence [fx-eq-words](../research/fx-eq-words.md) s9).
- **Context:** The default EQ words come from 13 captured counts and assume mid gain and mid frequency combine as a product. A full ARM capture (`tools/fx_eq_capture.py`) shows that form is up to 12.5 dB off for joint mid settings, and that every gain, pole and joint word follows a closed law.
- **Decision:** (1) `FirmwareFx::eq_word_laws` / `--eq-word-laws` (off, not in `ALL`) takes the words from the laws. (2) The default keeps the tables. (3) `tools/fx_eq_law.py` compares the port's words with a capture; the capture is not committed (D128).
- **Why:** `eq` is on by default (D173), so changing its words changes the default render, which is the owner's call (D22).
- **Alternatives:** Replace the tables in place (not done: changes the default). Commit a two dimensional table of the capture (not done: D128; the law makes it unnecessary).
- **Impact:** `fx/fw_eq_words.rs`, `fx/fw_eq.rs`, `fx/amp_tone.rs`, `render_opts.rs`, `fx_live_install`, [effects-and-routing](../specs/effects-and-routing.md), ROADMAP. A flip would also remove the need for the 13-point tables.
