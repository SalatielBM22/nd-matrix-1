### D30. The SMP post stage is unity; the piano defaults stay until the receiver is found

- **Status:** accepted 2026-11-14
- **Decided by:** Yuri Olive (PR for `feat/piano-bus-gain-run`; evidence [piano-bus-convention](../research/piano-bus-convention.md) section 2b)
- **Context:** OQ20 needed the real gain of the SMP post stage (`0x1C0918..0x1C0A70`) and the receiver convention of its serial ring before `firmware_bus_scale` or `firmware_layer_law` could become defaults (D22, D24, D26).
- **Decision:** Run the whole audio interrupt in the oracle (`sharc-ref` `irq ... break=PC` and `resume`, `tools/oracle_scenarios/smp_post_stage.scn`). Measured: with the ARM gate words open the post stage is unity, `ring = bus * 2^-29` (a `2^30` stroke is `2.0`), with a 100-interrupt `0.99 / 0.01` fade. `firmware_bus_scale` and `firmware_layer_law` stay opt-in; no default, `render_hash` or GUI changes.
- **Why:** The gain of the SMP side is now verified, but the end-to-end level also needs the receiver of the ring (FX or PNO SPORT input and the master scale to the codec), which was not found, and the layer level word was not traced to the voice gains (`0xC023195C`). D22 asks for end-to-end verification.
- **Alternatives:** Flip `firmware_bus_scale` now (the SMP side is known, the receiver is not: up to 12 dB of uncertainty remains); flip the layer law (untraced path).
- **Impact:** None on rendering. The oracle harness gains `break=PC`, `resume` and `NS4_IRQ_TRACE` for the next interrupt-level experiments.
cabinet taps fingerprint response test.
