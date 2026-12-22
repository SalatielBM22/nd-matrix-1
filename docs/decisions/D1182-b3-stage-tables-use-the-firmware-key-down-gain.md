### D1182. The B3 stage tables use the firmware key-down gain, and `STAGE_FIT` is removed

- **Status:** proposed 2026-12-22
- **Decided by:** task brief (close the B3 rows the firmware can answer); the repo owner reviews.
- **Context:** the capture scripts passed the velocity (100) as the gain of `0xC00BF890`; the real note-on path passes 256. The B3 tables of `--b3-processor on` were 100/256 of the firmware's, and D291 compensated with `STAGE_FIT = 1.76`.
- **Decision:** (1) Capture model 0 with `(key, 256, 0)` / `(key, 256, velocity)` (`tools/organ_b3_pass.keydown_args`) and regenerate the B3 tables and goldens. (2) `G = phi(S)` follows the ARM knots up to 511/512. (3) `STAGE_FIT` is removed (supersedes item 1 of [D291](D291-the-b3-stage-carries-an-empirical-gain-of-176-so-the-fitted.md)). (4) The Bass tables stay: the real path of model 5 calls other items (OQ90). Defaults and `render_hash` are unchanged.
- **Why:** the corrected stage sits within 0.8 dB of the tail path with no fitted gain, so the fit was covering the capture error.
- **Alternatives:** keep the old tables and the fit (rejected: every word differs from the firmware's, and `G` sits far below the ARM's on chords); scale the old tables by 2.56 by hand (rejected: voice word 23 does not scale linearly); apply the new gain to the Bass captures too (rejected: not the items the real path calls).
- **Impact:** `tools/organ_*.py`, `docs/research/data/b3-*.csv`, `organ/b3_fw_keys.rs`, `organ/b3_fw_stage.rs`, tests, [organ-keydown-gain](../research/organ-keydown-gain.md).
