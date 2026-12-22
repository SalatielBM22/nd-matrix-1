### D372. MDMA descriptor-list fetch size measured on the ADSP-21573 simulator; peek-port fetch timing and chained units stay open

- **Status:** accepted (renumber on merge; D371 is the highest in open PRs at 2026-12-21). No default or native-core changes.
- **Decided by:** research task (SHARC peripheral probes follow-up).
- **Context:** `periph/dma.rs` kept the descriptor word count `1 + NDSIZE` and the list flow as ASSUMED; [sharc-periph-probes-21573](../research/sharc-periph-probes-21573.md) left the descriptor-list run and the peek-port fetch timing unmeasured.
- **Decision:** Probes P4c and P6b added to `gen_periph_probe.py`. P4c: in list mode the fetch reads `1 + NDSIZE` words (`DSCPTR_CUR` ends at `+4 (1 + NDSIZE)`; the fifth word reaches `XMOD` only at `NDSIZE = 4`), a single-descriptor unit copies, keeps `CFG.EN`, and the descriptor's `INT` sets `STAT.IRQDONE`. The `dma.rs` rule is tagged EMPIRICAL (sibling chip functional model, never VERIFIED for the 21571). A unit whose descriptor carries a further list flow does not run on the simulator (artefact or unmodelled, not copied into the model). P6b (descriptor fetch before or after the trigger): inconclusive, the simulator ignores `TWAIT` in a fetched descriptor and the RX unit did not write the slot.
- **Why:** Only the register-level behaviour the simulator actually models is promoted; anything it ignores stays ASSUMED.
- **Alternatives:** Tag the chain behaviour from the manual (rejected: no reproducible check).
- **Impact:** Probe generator, committed dump, tests, doc tags only; `render_hash` unchanged.
