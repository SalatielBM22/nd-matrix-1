### D435. Key detector: a frozen held-out truth set, labelled from frames only

- **Status:** proposed (renumber on merge).
- **Decided by:** research task (bean `ns4-vkdh`).
- **Context:** The D378 numbers are in-sample and their pitches come from an audio transcriber.
- **Decision:** Keep `key_truth_heldout.json` separate. Its windows are labelled from frames before any detector runs on them, are not edited to fit detector output, and are not used to choose thresholds, geometry or rules. A window used for tuning stops counting as held-out. No default changes.
- **Why:** A detector judged on the windows it was chosen on looks better than it is: at +-1, `hands30_geo` precision is 27/31 in-sample and 35/95 on these windows ([video-key-detector](../research/video-key-detector.md) s9).
- **Alternatives:** Append to `key_truth.json` (rejected: mixes the two); a second labeller or an external judge first (not available without owner approval).
- **Impact:** `docs/research/data/key_truth_heldout.json`, `key_audio/`, `key_hands/`, `key_eval_heldout_results.json`, `tools/tests/test_key_heldout.py`, research s9. No tool logic changes.
