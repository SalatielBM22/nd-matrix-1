### D373. Opt-in window reads and per-pass delivery for the core aliases

- **Status:** accepted (renumber on merge; D372 is the highest in open PRs at 2026-12-21). No default or native-core changes.
- **Decided by:** research task (SHARC peripheral follow-up).
- **Context:** D287 forwards only writes into the other core's data window, after each ARM tick; reads and per-pass timing were open. D353 shows the PNO to FX transfer uses these aliases.
- **Decision:** `NS4_LLE_CORE_ALIAS_OPTS=reads,pass` on top of `NS4_LLE_CORE_ALIAS`: `reads` mirrors the other chip's words for every window address read; `pass` delivers writes at the writer's pass through the new `AudioBus` `PassHook`.
- **Why:** closest available approximation of live shared memory with per-chip private stores.
- **Alternatives:** read-through into the other chip's memory (needs shared ownership of two cores, deferred); always-on (rejected: digests must not change).
- **Impact:** `nord-sharc` window read log, `AudioBus::set_pass_hook`, `nord-lle` options; defaults unchanged.
