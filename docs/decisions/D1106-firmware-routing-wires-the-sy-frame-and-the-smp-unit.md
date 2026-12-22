### D1106. The firmware FX routing wires the SY frame to the synth cores and the whole SMP unit to both FX cores

- **Status:** proposed
- **Context:** The opt-in routing of D482 left samples silent (the SY frame had no receiver) and kept the ASSUMED piano port, which taps 2 of the 20 words the SMP sends.
- **Decision:** Under `--fx-routing firmware` only: the SY frame goes into the 80 word receive ring of PNO core 2, ORG core 1 and ORG core 2; each SMP unit is split, words 0..9 to FX core 1 and words 10..19 to FX core 2, at the slots its receive descriptors give. The `smp -> fx1` bus route is dropped from this wiring. Timing stays ASSUMED: one SY frame per bus tick, and two of the four SMP units of an FX pass. Numbers and limits: [lle-fx-routing](../research/lle-fx-routing.md).
- **Why:** The descriptors name the receivers. Sample and layer B piano programs that were silent now reach the host, and layer A piano no longer also feeds the layer B input.
- **Alternatives:** Send the SY frame to the FX cores (rejected: no descriptor does that); keep the SMP port (rejected: it loses layer B and copies layer A into it); deliver all four units (rejected: a ring half holds two).
- **Impact:** `crates/nord-lle/src/fw_route/`, `BusNode::set_unit_port` and `audio_bus_sy::SMP_UNIT_PORT` in `crates/nord-sharc/src/runner/`, [lle-engine](../specs/lle-engine.md), OQ86, OQ89, `.beans/ns4-fwr2`. The default wiring is unchanged.
