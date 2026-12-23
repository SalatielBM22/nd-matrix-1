### D1228. An accented arpeggiator step adds `0x38` to the key byte; opt-in `--synth-arp-accent-law`

- **Status:** proposed 2026-12-22
- **Decided by:** the synth session; owner to confirm and to decide the default flip.
- **Context:** The engine adds 32 (`ASSUMED`) to the MIDI velocity of an accented step. The ARM listener passes `0x38` for it, and a run of the booted firmware shows the key byte `min(g + 0x38, 127)` ([arp-accent](../research/arp-accent.md)).
- **Decision:** `SynthLayer::arp_accent_law` picks the lowest velocity whose key byte `g` reaches that target. The default is unchanged. The first note after a key press, which the harness sends without the boost, is boosted like the others.
- **Why:** The law is measured, but it changes how accented patterns sound, mostly at low velocities, so the default waits for the owner.
- **Alternatives:** Flip the default now (rejected: audible change); carry the key byte through the voice path (rejected: more engine change for at most 2 steps of `g`).
- **Impact:** `synth/perf.rs`, `synth/mod.rs`, `render_opts.rs`, `nord-tools/src/sweep_flags.rs`, `tools/arm_arp_accent.py`, spec `synth-engine.md`.
