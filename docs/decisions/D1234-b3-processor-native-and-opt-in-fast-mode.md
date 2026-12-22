### D1234. The B3 processor runs as native equations, bit identical; its fast f64 mode is opt-in (`--b3-processor-fast on`)

- **Status:** proposed 2026-12-22 (decided when the PR is merged)
- **Decided by:** the owner asked for the follow-up (native code for `0x121E2B`); the merge decides.
- **Context:** The B3 stage was the most expensive firmware organ stage: its processor `0x121E2B` ran on the compiled interpreter, `organ-b3` 1.72 ms per 128 frame block against the 0.8 ms budget (TD-15). D299 covers the generator and the Bass processor.
- **Decision:** `organ/b3_bass_fw/native/` holds `0x121E2B` as hand written equations (no listing bytes in git, D20, D128), exact by default and checked against the interpreter. `--b3-processor-fast on` runs the generator oscillator and this processor on `f64`; it is off by default, unlike the Bass stage (D299), whose default is fast.
- **Why:** Exact equations change no output bit but stay over the budget (1.38 to 1.44 ms). Fast mode is inside it (0.75 to 0.76 ms) and changes output bits (-121.7 dB RMS of the signal), so it needs a switch: no default changes.
- **Alternatives:** Fast by default, as the Bass stage (rejected here: changes the output of an existing option); `f64` inside the interpreter (no speedup: dispatch is the cost); a second thread (not needed for this budget).
- **Impact:** `organ/b3_bass_fw/native/`, `organ/b3_fw_stage.rs`, `render_opts.rs`, `bench.rs`; [organ-engine](../specs/organ-engine.md), [b3-stage-fw](../research/b3-stage-fw.md) s6, TD-15, ROADMAP 7b.3.
