### D1260. Unison on the firmware stage waves is opt-in

- **Status:** accepted
- **Decided by:** agent (opt-in only, D22)
- **Context:** the stage waves ignore the Unison knob; the ARM's Unison rows are known ([synth-stage-unison](../research/synth-stage-unison.md)).
- **Decision:** add `--synth-stage-unison`; keep the default.
- **Why:** the words match the LLE for the captured types, but no single-oscillator stage has been compared with it or with hardware at Unison above 0.
- **Alternatives:** enable by default (no D22 numbers); reuse the VA detune voices on the stages (not what the ARM writes).
- **Impact:** default renders unchanged. A default flip needs the comparison and the owner's approval.
