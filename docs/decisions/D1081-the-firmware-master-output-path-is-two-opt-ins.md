### D1081. The firmware master output path is two opt-ins; the master filter is a 2x interpolator

- **Status:** accepted.
- **Context:** the native master bus applies an ASSUMED peak compressor and a DAC one-pole, and its opt-in 4-section filter ran the firmware words at the host rate, which cuts -12 dB at 12 kHz. [master-output-interpolator](../research/master-output-interpolator.md) shows the firmware filter is a 2x interpolator, flat to 16 kHz.
- **Decision:** (1) `MasterBus::master_iir_enabled` runs the sections as a 2x interpolator of the host rate and keeps one phase. (2) `ns4 render-patch --firmware-master-stage`: that filter, no engine compressor, no one-pole, hard clip at 0.999. (3) `--firmware-master-compressor`: the master amount drives the firmware gain computer with the row words. Both default off and not part of `--firmware-all`.
- **Why:** the filter and the absence of a gain computer after the sum are VERIFIED; the host-rate mapping, the kept phase and a compressor on the master bus are ASSUMED, so nothing becomes default (D22).
- **Alternatives:** leave the 1x filter (rejected: it contradicts the oracle); run the whole master bus at 2x and decimate (rejected: a resampler for under 0.2 dB below 18 kHz); apply the 0.1866 master word (rejected: the engine level is OQ20).
- **Impact:** default renders unchanged. `master_iir_enabled` changes sound for anyone who set it in code (no CLI or GUI did).
- **Decided by:** agent, within the task's opt-in rule.
