### D442. The plugin reset swaps in a spare engine instead of building one
- **Status:** proposed (renumber on merge; D441 is used by the flush-to-zero pull request).
- **Decided by:** performance task for issue #691; owner approval by merging.
- **Context:** `reset()` built a new `Stage4Engine`: 18 to 29 ms, 194 allocations and 13.8 MB per call in a release build (4 vCPU Linux x86_64), against a 2.667 ms block deadline at 128 frames. nih-plug calls `reset()` on activation and may call it from the audio thread.
- **Decision:** `initialize` builds one spare engine and starts a builder thread. `reset()` does nothing but sync parameters when nothing was processed; otherwise it swaps the spare in (0.08 ms median) and the builder drops the used one and builds the next. With no spare ready, or no builder thread, it releases all notes and keeps the tails. The no-allocation property covers the default firmware options only: the spare does not carry the optional stages of non-default options, so restoring them after the swap can still allocate (follow-up).
- **Why:** Same resulting state as before (bit-identical output against a full rebuild), with no allocator call on the audio thread.
- **Alternatives:** Reset every voice, delay line and filter in place (touches every DSP module, and a missed state is silent); keep the rebuild (dropouts on every host reset).
- **Impact:** `spare_engine.rs`, `nord-plugin/src/lib.rs`, about 14 MB more per activated instance, [daw-plugin](../specs/daw-plugin.md).
