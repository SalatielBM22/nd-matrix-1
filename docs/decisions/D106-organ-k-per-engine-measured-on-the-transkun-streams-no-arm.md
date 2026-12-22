### D106. Organ `K` per engine measured on the Transkun streams; no ARM or SHARC gain word found, `K = 2.8` stays EMPIRICAL
- **Status:** accepted
- **Decided by:** Claude (agent), on the parent session's task
- **Context:** D85 left `K` open after the image audit. The follow-up asked for the ARM write capture, the FX mixer and hand-over, the ARM integer-table gains, and `K` per engine with the Transkun streams.
- **Decision:** (1) The 96,111 logged ARM-to-DSP writes hold no writer of `DM(0xB6518)`, no organ lane gain and no word tied to `2.8`, `2.729`, `1 / 0.21875`, `0.357` or `0.597` outside filter and parameter regions ([organ-output-law](../research/organ-output-law.md) s6.3). (2) `K` needed per engine on the Transkun stream, whole-segment RMS: Vox 1.7 to 1.8, Pipe organ-only 3.6 to 6.2, B3 4.9 to 8.4 (rotary drive); data in `docs/research/data/organ_k_per_engine.json`. (3) `K = 2.8`, the `Chain` opt-in and every default stay as they are.
- **Why:** The 13 dB spread follows the rotary drive and the velocity scale, so a new constant would be another fit, not a derivation (D22 not met).
- **Alternatives:** Per-engine `K` defaults (rejected: Transkun velocities are ordinal, B3 and Pipe are not linear in `K`); promote `Chain` (rejected: 12 to 20 dB under the clips).
- **Impact:** Docs and data only; no audio or `render_hash` change. Not run: Piano to Organ program-recall ARM capture, PNO lane to FX hand-over (OQ24, audio-remaining row 3).
