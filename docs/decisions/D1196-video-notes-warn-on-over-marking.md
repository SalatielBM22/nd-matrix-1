### D1196. Video notes warn when the skin mask over-marks; the colour rule stays

- **Status:** proposed
- **Decided by:** research task (bean `ns4-fe16`), owner to review.
- **Context:** The `video_ref` fingertip check confirms every audio event on `OWQHkuJNDQ4` and `hR31DQrxfT4`: warm-lit white keys pass the absolute RGB skin limits, `fingertips` then marks a key every 10 px, and the default crop mostly misses the keyboard of the DSoundman clips ([video-key-detector](../research/video-key-detector.md) s10.9).
- **Decision:** `detect_played_notes` reports `video_check` (`keys_marked_median`, `over_marked`) and `video_ref.py notes` warns when the median frame marks more than 10 keys, one per finger. `confirmed` and the skin limits are unchanged.
- **Why:** The bound of 10 comes from the hand, not from a fit. A tighter `r-g` limit would be picked on the truth clips, both held-out videos included, loses right notes (16 of 149 at 20) and leaves precision near 0.2.
- **Alternatives:** Raise the `r-g` limit (rejected above). White-balance the frame or subtract the median frame (rejected: pooled recall falls as much or more). Confirm nothing on an over-marked clip (rejected: silently changes note lists, and the warning already says what the number is worth).
- **Impact:** Note lists do not change. A caller that trusts `confirmed` should read `video_check` first. `over_marked` false does not make the check accurate (precision 0.158, s10.4).
