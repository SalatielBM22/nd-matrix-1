### D47. The SAMPLES pitch law stays opt-in; the voice update runs in the harness with a queue pump and one DSP status bit

- **Status:** accepted 2026-11-14
- **Decided by:** Yuri Olive (PR for `feat/arm-sy-voice-update`; evidence [synth-sample-kernel-rule](../research/synth-sample-kernel-rule.md) section 12)
- **Context:** D38 left the voice update `0xC01E00AC` unreached (voice groups not registered, ring consumer task not run).
- **Decision:** (1) `tools/arm_sy_voice.py` plays the consumer: it pops the handler queue `0x9062E330` and calls the event thunks, and sets the DSP status bit `[0xC05B0454 + 4 [r5 + 4]] & [r5 + 8]` that the update waits for after the prepare message (meaning ASSUMED: "SY voice ready"). (2) `--sample-pitch fw` stays opt-in.
- **Why:** The voice groups are registered by slot 0 at note-on; the earlier spin was the DSP handshake (20,404 resends in 3 M instructions), not missing groups. The pitch law is bit-exact on nine captured words, but the ARM feeds it a per-zone key `[zone + 0x60]` and tune `[zone + 0x10]` that the engine does not model (it uses `key - root + 60`), and the DSP step join is open (a `sharc-ref` replay of the ARM message list leaves the step at 0).
- **Alternatives:** Forge the status bit in the firmware image (rejected: a harness hook is enough and visible); rebuild `sample_pitch_fw` on the per-zone fields now (rejected: the source of those fields in the sample map is not decoded).
- **Impact:** None on renders; a new tool and tests; OQ22 and TD-08 narrowed.
