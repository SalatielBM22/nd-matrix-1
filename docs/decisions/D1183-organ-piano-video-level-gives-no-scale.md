### D1183. The one-recording organ against piano test gives no scale; `K = 2.8` and both defaults stay

- **Status:** accepted
- **Decided by:** Claude, per the task and D22; no default change.
- **Context:** OQ24 leaves `K = 2.8` `EMPIRICAL`. One DSoundman video plays an organ and a piano program alone at 0.0 dB layer faders ([organ-piano-video-level](../research/organ-piano-video-level.md)). Native default organ against piano is -2.5 / +0.9 dB from it, with a plausible range of -4 to +6.5 dB.
- **Decision:** add no scale, opt-in or default. Keep `tools/organ_piano_video_level.py` as a same-recording check for a later change to either level.
- **Why:** 0 dB is inside the range, the piano velocity alone moves the result by about 4 dB per 15 steps, and the video fixes only the ratio, so it cannot separate `K` from the piano level.
- **Alternatives:** an opt-in organ scale from one passage (rejected: the two piano passages differ by 3.4 dB and straddle zero); reading `K` against `--firmware-piano-chain` (rejected: that puts the organ under its verified chain, and the piano path is open, D475).
- **Impact:** one research note, two tools with tests, data JSON, OQ24, `audio-remaining.md` row 3. No engine code, `render_hash` unchanged.
