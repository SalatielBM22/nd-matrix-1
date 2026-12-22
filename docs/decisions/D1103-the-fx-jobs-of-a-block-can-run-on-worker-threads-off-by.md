### D1103. The FX jobs of a block can run on worker threads, off by default

- **Status:** proposed.
- **Decided by:** pending (owner).
- **Context:** Heavy presets miss the 2.667 ms block deadline (#691, #654). D1097 splits a block so that each layer rack is an independent job; the racks are about half of a worst case block.
- **Decision:** A process wide `FxPool` of at most `min(cores - 1, 3)` threads runs the seven jobs together with the audio thread. It is off unless `NS4_FX_WORKERS` is set. The standalone and plugin callbacks render through `render_frames`, which is bit identical to `render_frame` per frame.
- **Why:** Output is bit identical and the mean block time falls, but p99 and the worst block did not reliably improve on the measured host ([fx-worker-pool](../research/fx-worker-pool.md)). It stays opt-in for that, and because a preempted worker delays the block, macOS workers have no real-time priority (Linux workers copy the caller's class, `libc`, only if allowed to), and nothing was measured on Windows, macOS or inside a DAW.
- **Alternatives:** On by default (rejected until the hosts above are measured); one pool per plugin instance (rejected: instances would oversubscribe the cores); spinning workers (rejected: a busy core per worker while idle); a thread pool crate (`rayon` injects through locked queues and allocates); the CLAP thread-pool extension (`ASSUMED` not exposed by nih-plug, and VST3 has none); splitting the layer generators too (Organ B reads Organ A frame by frame; not prototyped).
- **Impact:** `fx_pool/` (with `libc` on Linux, already in the lock file), `engine/block.rs`, the standalone callback, the plugin `audio_out.rs` and `initialize`, `ns4 bench --fx-workers`, [fx-worker-pool spec](../specs/fx-worker-pool.md).
