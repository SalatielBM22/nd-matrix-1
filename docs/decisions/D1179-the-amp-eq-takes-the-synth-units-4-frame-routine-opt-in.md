### D1179. The Amp EQ takes the synth units' 4-frame routine opt-in (`--eq-unit-calls`)

- **Status:** proposed 2026-12-22. No default changes.
- **Decided by:** pending owner (task from the coordinating session; evidence [fx-eq-words](../research/fx-eq-words.md) s8).
- **Context:** D158 left the Amp EQ uncompared: the port ran a 2-frame routine and the live pass is 4 frames. The ARM boot scripts install the 4-frame routine `0x124497` on the three synth Amp units and the 2-frame one on the piano and organ units.
- **Decision:** (1) `FirmwareFx::eq_unit_calls` / `--eq-unit-calls` (off) runs the 4-frame routine on the synth layer chains and the 2-frame one elsewhere; `LayerFxChain::eq_frames` sets it by hand. (2) The words stay the piano unit's; the synth unit's words, designed for twice the frame rate, are not wired. (3) Both routines are compared live in `tools/fx_vs_oracle.py` (56 of 56 cases, null -137 dB or better).
- **Why:** The two routines differ when bass and mid are both set, and the difference is large on synth layers (computed from the words: 17.8 dB with both at -60 for the 2-frame routine, 0.9 dB for the 4-frame one). A default change is the owner's call (D22).
- **Alternatives:** Make it the default (not done: D22). Wire the synth words and the `2 F` rate at the same time (not done: needs a rate change of the stage).
- **Impact:** `fx/fw_eq.rs`, `fx/fw_eq_stack.rs`, `fx/amp_tone.rs`, `render_opts.rs`, [fx-eq-words](../research/fx-eq-words.md), [effects-and-routing](../specs/effects-and-routing.md), ROADMAP. Latency on the synth chains rises from 2 to 4 frames with the flag on.
