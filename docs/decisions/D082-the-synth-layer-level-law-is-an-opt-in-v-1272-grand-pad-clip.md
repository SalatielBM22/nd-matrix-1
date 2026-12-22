### D82. The synth layer level law is an opt-in `(v / 127)^2` (Grand Pad clip)

- **Status:** superseded by [D87](D087-the-synth-layer-level-law-v-1272-is-the-verified-default.md) (the default); accepted before that
- **Decided by:** Claude (agent), pending the user's listening check
- **Context:** The factory program `A:43 Grand Pad` (piano Grand + SuperSaw pad, synth layer level 0.567) sounds odd against the Part A video at 1169 s ([grand-pad-vs-video](../research/grand-pad-vs-video.md)). With the Transkun notes the default render is within 2.3 dB RMS, but the pad is +4.1 dB hot below 130 Hz. The piano and organ layer faders follow the verified `(v / 127)^2` (D26); the synth layer handler (`0xC011BB48`) was not run and the DSoundman fader move at 0.7 reads linear (-2.7 dB against -3.1).
- **Decision:** `Stage4Engine::synth_layer_law` and `--firmware-synth-layer-law` apply `(v / 127)^2` to the synth layers (`piano::downstream::layer_gain`). Off by default; `firmware_all` does not set it.
- **Why:** The Grand Pad score is best at the squared level (1.24 against 1.46 linear and 2.69 at level 1.0; RMS +0.6 dB against +2.3), but it is one clip with estimated notes and the other clip contradicts it, so the evidence does not meet the D22 bar for a flip.
- **Alternatives:** Flip the default (rejected: conflicting clips, Space Drama II and the 15 synth validation clips not re-run); leave the flag out and only document (rejected: the clip comparison needs the switch).
- **Impact:** `engine/mod.rs`, `engine/mix.rs`, `render_opts.rs` (test `synth_layer_law_squares_the_fader_only_when_selected`), `emu_vs_hw_segments.json` segment `pianopad_grand`, OQ22. Default renders and golden hashes unchanged.
