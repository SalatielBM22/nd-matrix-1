### D485. The firmware delay feedback filter is opt-in

- **Status:** superseded by [D1152](D1152-delay-filter-and-b3-wheel-law-join-the-default.md) (the default): the filter is on by default, `--legacy-delay-fb-filter` restores the engine filter.
- **Decided by:** the repo owner, through D1152.
- **Context:** The engine filters only the repeats with 280 Hz / 2.2 kHz one-poles (no recorded source). The firmware filters the input and the repeats with a feedback-dependent all-pass pair, also with the filter off (s3).
- **Decision:** `FirmwareFx::delay_fb_filter` (`--fx-delay-fb-filter`) runs that pair on what enters the line, in place of the engine filter. Corners are evaluated at the engine rate.
- **Why:** Closed form within 2 ulp of the ARM words, kernel null 3.8e-7 against the oracle.
- **Alternatives:** A 1,024-word table per unit kind (rejected: firmware-derived data, D128, and the closed form is exact enough); wait for the whole routine (rejected: its waveshaper and damping words are not captured).
- **Impact:** `fx/fw_delay_fb.rs`, shared with `FwDelay`. Flip proposed: 144 factory renders change, median 0.02 dB, max 1.94 dB, no new clipping ([fx-delay-feedback-words](../research/fx-delay-feedback-words.md) s7).
