### D482. The LLE engine can route the tone chips into the FX cores as the DMA descriptors say (opt-in)

- **Status:** proposed (renumber on merge; D480 to D484 reserved for this task; the owner has not decided). Default off, default digests unchanged.
- **Decided by:** Gate 2a task (`ns4-lle4`).
- **Context:** `load::default_routes` is ASSUMED (all sources into one FX core 1 block, `fx1 -> fx2` into a transmit buffer), so the LLE could not serve as an oracle for the FX input. The images hold the descriptors.
- **Decision:** `nord_lle::fw_route` and `lle_engine_run --fx-routing firmware` (default `assumed`). Buffers, word order and the split over the two FX cores come from the descriptors; the pairing of transmitter and block and the timing are stated as ASSUMED. SMP keeps its serial port route; SY is not routed. Numbers: [lle-fx-routing](../research/lle-fx-routing.md).
- **Why:** Descriptor wiring puts the PNO core 2 audio and clock words exactly on the ungated input and clock pair that the FX listing reads. Organ and synth programs that were silent now reach the host.
- **Alternatives:** Make it the default (rejected: digests and pins would move, samples would go silent); keep `sy -> fx1` next to the descriptor wiring (rejected: it writes into a block that belongs to another transmitter and no evidence gives SY a receiver); copy through the frame bus (rejected: it carries stereo frames, not 80-word blocks).
- **Impact:** `crates/nord-lle/src/fw_route/`, `BusNode::{detach_input, port_frames}` in `crates/nord-sharc/src/runner/audio_bus*.rs`, `lle_engine_run`, [lle-engine](../specs/lle-engine.md), [ROADMAP](../ROADMAP.md), OQ89, `.beans/ns4-lle4`.
