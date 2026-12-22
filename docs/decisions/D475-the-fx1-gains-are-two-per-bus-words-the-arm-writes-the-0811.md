### D475. The FX1 gains are two per-bus words the ARM writes; the 0.811 factor is retagged VERIFIED; FX1 does not explain the organ and piano spread

- **Status:** accepted (renumber on merge; D475 to D479 are reserved for this task).
- **Decided by:** Claude, per the task and D22; no default change.
- **Context:** [D369](D369-the-synth-layer-gap-between-the-lle-lane-and-the-native.md) left the factor 0.811 between the measured FX1 gain (0.1513, one run) and the master word 0.1866 ASSUMED (fade-in or start-up volume) and assumed the piano takes the synth gain.
- **Decision:** record that FX core 1 multiplies each input bus by two ARM-written words: synth `0.25 x 3.25`, SMP `1.14 x 2.5`, with both SMP pairs reaching the master output at that bus gain ([fx1-stage-gains](../research/fx1-stage-gains.md)). Retag the 0.811 factor in `level_chain.rs` to VERIFIED and replace the piano helper and its "within 1 dB" test. Add `tools/fx1_bus_gains.py` and `tools/lle_fx1_census.py`. No native default, opt-in flag or render change.
- **Why:** the words are in the boot log, the product is reproduced by injection on `sharc-org`, by pokes in the engine and on 27 of 27 sounding census programs. The piano path reads past the DAC clip and the organ bus is unknown, so no level default can rest on it.
- **Alternatives:** a native FX1 gain (rejected: LLE stage, D369); treating 2.85 as the piano level default (rejected: clips decide, and the reading clips).
- **Impact:** `level_chain.rs` (tests only use it), two tools, one note, one data CSV, OQ24, OQ86, spec `lle-engine.md`. `render_hash` unchanged.
