### D1118. Piano Unison from the ARM is an opt-in

- **Status:** proposed
- **Decided by:** pending owner review
- **Context:** OQ73. The core plays piano Unison as a detuned copy of each voice at 3.5 / 7.0 / 11.5 cents (ASSUMED). The ARM starts different voices ([piano-unison](../research/piano-unison.md)).
- **Decision:** `PianoLayer::firmware_unison` / `--piano-unison-fw` plays the ARM's voices, detune and pan words. Default off; not part of `--firmware-all`.
- **Why:** voices, detune and words are measured. The pan law, channel order and the LLE's channel phase under Unison are not.
- **Alternatives:** make it the default (rejected: D22, no audio reference); keep only the research note (rejected: the port is small and testable).
- **Impact:** one more option; default renders are bit-identical.
