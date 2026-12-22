### D430. Key-detector changes are judged leave-one-window-out

- **Status:** proposed (renumber on merge).
- **Context:** The D378 numbers are in-sample (58 notes, 3 windows, 2 videos).
- **Decision:** Any threshold, preset or combination rule is chosen on the other windows and scored on the held-out one (`tools/key_lowo.py`), with Wilson 95% intervals and n per fold. Added truth files are scored with `--extra-truth`.
- **Why:** In-sample selection gains one note that disappears held out ([video-key-detector](../research/video-key-detector.md) s7).
- **Alternatives:** in-sample tables only (optimistic); leave-one-video-out (one training video, not informative yet).
- **Impact:** `tools/key_lowo.py`, `data/key_lowo_results.json`. Geometry presets and the fingertip source are still not held out.
