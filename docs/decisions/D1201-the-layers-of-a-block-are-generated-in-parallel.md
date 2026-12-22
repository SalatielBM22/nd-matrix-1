### D1201. The layers of a block are generated in parallel on the FX pool

- **Status:** accepted.
- **Decided by:** owner (2026-12-22) asked for parallel layer generation with bit identical output.
- **Context:** With the FX racks on the pool ([D1164](D1164-fx-workers-on-by-default-on-windows-and-linux.md)), layer generation was the largest serial part of a heavy block.
- **Decision:** The generate stage is six jobs (three synth layers, the organ pair, two pianos) with their own fork/join before the FX one, under the same `NS4_FX_WORKERS` setting and 32 frame threshold.
- **Why:** `worst` at 128 frames, 3 workers, 4 vCPU Linux guest: mean 3.20 to 1.78 ms and late blocks 65 % to 1.7 % back to back, with identical output ([fx-worker-pool](../research/fx-worker-pool.md) section 6).
- **Alternatives:** One job that generates a layer and runs its rack, waking the workers once (not done: SIMD across racks is being prototyped and needs the racks as a stage of their own); organ A and B as two jobs (B would lose the shared wheel waveforms).
- **Impact:** Up to two worker wake-ups per range of 64 frames instead of one. `engine/generate/`, [fx-worker-pool spec](../specs/fx-worker-pool.md), [effects-and-routing](../specs/effects-and-routing.md) section 2.11.
