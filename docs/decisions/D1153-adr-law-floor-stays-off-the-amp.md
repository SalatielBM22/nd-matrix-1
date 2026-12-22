### D1153. `--synth-fw-adr-law` keeps the 0.5 decay floor off the amp

- **Status:** proposed 2026-12-22
- **Decided by:** task of the parent session (fix the consumer, not the verified values); owner to confirm.
- **Context:** the switch moved factory programs by up to 14 dB with two new clipping programs ([optin-batch-measurement](../research/optin-batch-measurement.md)). The strip path used the chain floor as amp gain, which D210 tagged ASSUMED ([synth-adr-sustain-consumer](../research/synth-adr-sustain-consumer.md)).
- **Decision:** with the switch the amp takes the settled, velocity scaled attack only. The filter keeps the attack and the floor. This replaces the amp half of D210 in the engine; the chain facts of D210 stand.
- **Why:** the manual has a finite Decay fade to silence; the floor causes three of the four factory jumps over 6 dB; no local oracle observes the amp gain, so the audible reading was never verified.
- **Alternatives:** keep the floor on both (rejected: held notes stay at -6 dB against the manual); remove it from the filter too (rejected: the oracle shows the filter floor reaching the cutoff); add a second switch (rejected: a variant with no evidence for it).
- **Impact:** `synth/{strip_path,fw_adr_law,mod}.rs`, `render_opts.rs` doc, spec. The amp no longer follows the 4 % Hold droop of the oracle chain. `render_hash` unchanged.
