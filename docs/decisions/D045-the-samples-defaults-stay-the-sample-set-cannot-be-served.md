### D45. The SAMPLES defaults stay; the sample set cannot be served through the library loader

- **Status:** accepted 2026-11-14
- **Decided by:** Yuri Olive (PR for `feat/arm-sample-set-harness`; evidence [synth-sample-kernel-rule](../research/synth-sample-kernel-rule.md) section 10)
- **Context:** D35 left `--sample-kernel key` and `--sample-pitch fw` opt-in until a SAMPLES layer runs in the ARM harness (key field `[voice + 8]`, pair-block word to step join). The task was to serve the sample set from the local backup so that the layer loads.
- **Decision:** No default flips. `tools/arm_sample_probe.py` records the attempt: the generic library loader never binds an `.nsmp4` (object states 3, 4, 7 for every type word of its compare chain), the synth voice event ends at the empty sample slot list for all five layer objects, and the ARM pitch word is written to `0x9219E + 0x20`, outside the pair block of its voice and not to the table entry `0x93580`.
- **Why:** D22 needs the end-to-end run. The two claims to flip (key without transposition; the firmware step scale) are still structural or law-only, and the join found a mismatch between the ARM word target and the table the DSP reads, so the EMPIRICAL step model stays the only calibrated one.
- **Alternatives:** Forge a sample slot object (rejected: proves nothing about the key field); flip `--sample-kernel key` on the structural evidence (rejected, as in D35); replace the step model by `word(key) / word(60)` (rejected: not joined).
- **Impact:** None on renders or `render_hash`; one new tool and tests.
