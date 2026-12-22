### D385. SPI2 peek port, chained descriptors and P6b: not a stall on the measured ORG Core1 path, unreachable in nord-lle; the ORG ring is pinned with its real CFG words

- **Status:** accepted (renumber on merge; D385 unique among main and open PRs at 2026-12-21). No default or native-core changes.
- **Decided by:** research task (SHARC I/O gaps follow-up).
- **Context:** The task asked to close three gaps (P6b peek-port timing, SPI2 completion, chained descriptor lists) because the LLE might stall on them.
- **Decision:** Measured first, on the ORG Core1 init under `sharc-run --sc57x 1` only ([sharc-spi2-peek-chain](../research/sharc-spi2-peek-chain.md)): `nord-lle` never enables `Sc57x`, the ORG Core1 init under `sharc-run --sc57x 1` reaches its idle loop with SPI2 enabled and answers 3-word frames, and the descriptor ring chains correctly. No code is changed. Test `a_three_word_frame_gets_one_three_word_reply` pins the ring with the image's real CFG words (only the first RX descriptor has `TRIG`, previously documented as all three). P6b stays ASSUMED.
- **Why:** Behaviour that no firmware path waits on, and that the simulator cannot measure, would only add ASSUMED code.
- **Alternatives:** Model busy/ready timing for the peek port (rejected: unmeasurable, no consumer); wire `Sc57x` into LLE chips now (deferred, no message path needs it).
- **Impact:** `periph/peek_frame_tests.rs`, `docs/research/sharc-spi2-peek-chain.md`, the CFG column of `sharc-chip-identity.md`, [D372](D372-mdma-descriptor-list-fetch-size-measured-on-the-adsp-21573.md) follow-up parked (P6b stays ASSUMED, no consumer). `render_hash` unchanged.
