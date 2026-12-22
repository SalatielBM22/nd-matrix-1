### D1164. FX workers on by default on Windows and Linux

- **Status:** accepted.
- **Decided by:** owner (2026-12-22).
- **Context:** [D1103](D1103-the-fx-jobs-of-a-block-can-run-on-worker-threads-off-by.md) shipped the worker pool off by default. Heavy presets still miss the block deadline (#691, #654), and nobody sets an environment variable before a DAW.
- **Decision:** An unset `NS4_FX_WORKERS` means `auto` on Windows and Linux. macOS and other hosts stay on one core. `0` turns it off.
- **Why:** On Linux the mean block time of `worst` falls by about 30 % with identical output, where the audio thread is not real-time or the process may raise its workers; with `rtkit` alone the workers claim nothing and nothing is gained. Windows workers are raised like the callback thread. The owner accepted that p99 does not always improve and that Windows is not measured ([fx-worker-pool](../research/fx-worker-pool.md) sections 2 and 5).
- **Alternatives:** Keep it opt-in (rejected by the owner); on for macOS too (rejected: workers run at normal priority, so the audio thread can wait on a preempted one); measure a dedicated host first (the owner's machine is busy).
- **Impact:** Standalone and plugin use up to 3 extra threads. A preempted worker can lengthen a block. `fx_pool/mod.rs` (`ON_BY_DEFAULT`), [fx-worker-pool spec](../specs/fx-worker-pool.md).
