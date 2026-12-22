### D102. The synth cutoff with a sounding voice is exponential; no type factor is replaced yet

- **Status:** accepted 2026-11-15 (findings and tool; no default changes)
- **Decided by:** Claude (agent); evidence [synth-cutoff-voice-law](../research/synth-cutoff-voice-law.md)
- **Context:** The cutoff type factors (LP12 / BP 1.4, Ladder24 0.8, SUPER LP24 4.4, `p_type.rs`) were fitted on clips. The ARM word `(knob - 52) << 24` is type independent, and the idle pass maps it linearly (`R` ramp), which disagreed with the displayed Hz (4.8 kHz against 277 Hz at knob 52).
- **Decision:** Record the voice-state law as VERIFIED (ORG core 2 in `sharc-org` with the key word of `0xC01EC690` in `DM(0xC1DCC)`): `atan(R)` is exponential in the knob, 12 knobs per octave (max deviation 0.0023 semitone, 128 knobs), `fc_nat = 140.626 Hz * 2^((knob - 52 + trk (note - 60)) / 12)`, key tracking `trk` in `{0, 1/3, 2/3, 1}`; display over `fc_nat` = 1.971. Keep every fitted factor and every default; add `tools/synth_cutoff_note_probe.py`, its test and the table.
- **Why:** The law of the voice is derived, but the Hz unit of the Rust stages needs one more fact (stage calls per DSP frame, `F` against `2 F`), and the resonance word to table position and the `kFltType` to stage link are still ASSUMED; replacing the factors without them would swap one fit for another (D22).
- **Alternatives:** feed `fc_nat` into the engine now (rejected: the unit is open and would move the three clips by a factor of about 2); drop the factors (rejected: no clip evidence).
- **Impact:** docs, one tool, one test, one data table; OQ22 and audio-remaining item 12 updated; no Rust change, no `render_hash` change. The four missing captures are listed in the research note s4.
