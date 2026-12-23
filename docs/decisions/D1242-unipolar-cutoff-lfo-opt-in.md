### D1242. The DSP's unipolar cutoff LFO is opt-in

- **Status:** accepted
- **Decided by:** agent (opt-in only, D22)
- **Context:** the DSP's LFO word is `(wave + 1) / 4` ([synth-lfo-output](../research/synth-lfo-output.md)); the default law (D326) centres the cutoff swing on the knob.
- **Decision:** add `--synth-lfo-unipolar`; keep the default.
- **Why:** the range is read from the code and probed, but no hardware recording has scored it.
- **Alternatives:** change the default now (no D22 numbers); scale the centred swing by half (keeps a bottom the DSP never reaches).
- **Impact:** default renders unchanged. A default flip needs the Dual Gates clip score and the owner's approval.
