### D358. `--piano-slew-fw` sits 11.2 dB under the LLE SMP lane because of the bus unit; opt-in `--piano-smp-ring`
- **Status:** accepted (renumber on merge; on 2026-12-21 D352 to D357 are taken or proposed: #997 D352, #989 D353, #1001 D354/D357, #1000 D355, #995 D356).
- **Decided by:** Claude, per D22; no default change.
- **Context:** PR 992 measured the LLE SMP lane 11.6 to 11.7 dB over `--piano-slew-fw` at velocities 32 to 127, with a 0.10 dB spread.
- **Decision:** add `--piano-smp-ring` (`PianoLayer::smp_ring_scale`), the sample path read as the SMP ring float (`2.0` per `y / 8192`, `downstream::SMP_RING_SAMPLE_SCALE`, derived from the VERIFIED shift 17 and ring word `2^-29`), opt-in. [piano-slew-ring-gap](../research/piano-slew-ring-gap.md): with it the native held RMS is within 0.50 dB of the LLE SMP lane at all four velocities.
- **Why:** the gap does not move with velocity, so it is not the stroke level or the rate word; `20 log10(2 / 0.55)` is 11.21 dB. The 0.4 to 0.5 dB residual is open. No stage between the ring and the DAC is claimed (PR 992 M3: ring at -96 dBFS without the tap).
- **Alternatives:** change the default unit (rejected: D331 calibrates the default to the clips); reuse `--firmware-piano-chain` (rejected: it carries the `0.3732` FX path, which leaves the LLE host about 5 dB hotter than predicted).
- **Impact:** one opt-in flag, docs, data; `render_hash` unchanged.
