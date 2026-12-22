### D1097. The engine renders in blocks of up to 64 frames; the seven FX racks are independent jobs

- **Status:** accepted.
- **Decided by:** owner, 2026-12-22 (asked for block processing and SIMD after [simd-eval-691](../research/simd-eval-691.md), relayed by the coordinating session).
- **Context:** Heavy presets take about 3.1 ms of a 2.667 ms block. D501 measured that a block API alone removes little; running the racks on several cores needs one.
- **Decision:** `process_block` and `process_block_multi` run three stages over at most 64 frames: layers (frame by frame), one `FxJob` per rack, mix. `render_frame_multi` is a block of one frame, so there is one code path. MIDI stays between calls.
- **Why:** A rack owns all its state and reads only its own signal, the morph controllers and the tempo, which are constant inside a call, so jobs can run in any order with no change of output ([block-render-691](../research/block-render-691.md)).
- **Alternatives:** keep the frame loop (D501; no unit of work to hand to another core); a thread per rack with a per frame barrier (synchronisation 48,000 times a second); blocks through the generators too (Organ B depends on Organ A frame by frame, and it gains nothing alone).
- **Impact:** `engine/{block,mix,mod,output_routing}.rs`, [effects-and-routing](../specs/effects-and-routing.md) section 2.11. Callers of `render_frame` (standalone, plugin) are unchanged and see blocks of one.
