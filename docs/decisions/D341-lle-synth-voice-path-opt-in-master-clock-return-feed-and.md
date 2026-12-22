### D341. LLE synth voice path: opt-in Master Clock return feed and synth voice tap as ASSUMED stand-ins

- **Status:** accepted (renumber on merge; D340 is the highest on `origin/main` at 2026-12-20). No default changes.
- **Decided by:** project owner (task given in chat 2026-12-20: trace the silent synth lanes and fix or stand in for the missing step, opt-in, tagged).
- **Context:** `lle_golden` `pno-key` and `sy-key` are silent for A:28 Boxxx. [lle-synth-voice-path](../research/lle-synth-voice-path.md): the arp never sends a key word because the one-word SPI read `0xC0011B60` is not hooked by `DspReturn`, and the synth voice (records `DM(0xC1F89 + 0x36c)`) is never mixed to a lane.
- **Decision:** add `--master-clock` (hook `0xC0011B60` as `Hook::DspReadWord`, feed PNO core 1 `DM(0xB0164..)` into the return shadow each tick) and `--synth-tap` (add moved voice records to the pno2/org2 frames) to `lle_engine_run`, plus measurement helpers `--probe`, `--arm-peek`, `--arm-count`, `--return-log`. Both stand-ins are tagged ASSUMED and off by default.
- **Why:** it gives a non-zero host peak for Boxxx (held key and arp) so the native synth can be compared end to end, without claiming the missing hardware path is understood.
- **Alternatives:** wait for a live return layer and the real mix stage (not understood yet); patch the arp position in the harness as `tools/arm_arp_events.py` does (not available in the Rust engine).
- **Impact:** `crates/nord-arm/src/machine/{hooks,dsp_return}.rs`, `crates/nord-lle/src/{arm,engine,return_feed}.rs`, `crates/nord-sharc/src/runner/{audio_bus,audio_bus_node,audio_bus_voice}.rs`, `lle_engine_run`, [lle-engine](../specs/lle-engine.md).
