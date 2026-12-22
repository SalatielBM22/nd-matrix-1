### D1136. The picture-proposing note detector stays an offline tool

- **Status:** proposed
- **Decided by:** research task (bean `ns4-58nt`), owner to review.
- **Context:** On 330 picture-labelled notes of four DSoundman clips, the fingertip rule on `audio_notes` events scores F1 0.237. A detector that proposes notes from the key backs, combined with Transkun, `audio_notes` and fingertips, scores 0.736 leave-one-video-out ([video-key-detector](../research/video-key-detector.md) s10).
- **Decision:** `tools/key_edge.py` and `tools/key_combine.py` stay evaluation tools. `video_ref` is unchanged. `data/key_truth_v2.json` is frozen: fixes to labels go in a new file, and `zhdWGoWux1w` stays its held-out video.
- **Why:** The labels share their cue with the new detector, the held-out video was seen before the detector was rewritten, and on piano programs Transkun alone is better (0.946 against 0.806).
- **Alternatives:** Make the combiner the default note source for `video_ref` (rejected: no clean test, and it needs per-video key rows read by eye). Use Transkun for every program (rejected: F1 0.023 on the organ windows).
- **Impact:** Note lists for organ and synth passages can be built offline with `key_ds_eval.py`; a fifth, untouched video is needed before any default changes.
