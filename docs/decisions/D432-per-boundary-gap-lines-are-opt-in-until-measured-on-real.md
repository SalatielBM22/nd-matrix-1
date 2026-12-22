### D432. Per-boundary gap lines are opt-in until measured on real frames

- **Status:** proposed (renumber on merge).
- **Context:** The two-band gap affine has 5 to 8 px rms on the real clips.
- **Decision:** Add `tools/key_gaplines.py` (one Theil-Sen line per boundary) as `key_eval.py hands30_lines`; `calibrate` is unchanged.
- **Why:** It is testable on synthetic images; its effect on real frames needs clips that are not in the repository.
- **Alternatives:** wait for frames (no code to measure then); replace the affine now (unmeasured).
- **Impact:** new module, one opt-in variant.
