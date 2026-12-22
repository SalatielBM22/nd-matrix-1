### D431. No audio x video combination variant is adopted

- **Status:** proposed (renumber on merge).
- **Context:** Confidence weighting (neighbour weight, time taper, audio strength rank) might separate true from false events better than the flat rule.
- **Decision:** Keep the shipped rule and `video_ref.py` unchanged. The variants stay opt-in in `tools/key_rules.py`.
- **Why:** Held out at +-1: shipped 27/31, video-weighted 26/30, audio mix 27/34, all combined 26/32 (s7). Three windows cannot show a small gain either way.
- **Alternatives:** adopt threshold 0.15 (in-sample 28/32 only).
- **Impact:** evaluation only.
