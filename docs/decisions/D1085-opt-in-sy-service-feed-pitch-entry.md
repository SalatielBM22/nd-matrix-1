### D1085. Opt-in SY service feed: the Sample pitch entry has no writer once the SY interrupt runs

- **Status:** proposed 2026-12-22.
- **Decided by:** pending (task from the main session, OQ22).
- **Context:** With the served library the SY audio interrupt waited for the bus release `DM(0x93DF6) = 0` and never received it, because the engine delivers ARM messages between passes only. The hunt for the writer of the pitch entry `e` could not go past boot.
- **Decision:** `lle_engine_run --sy-service-feed` (default off) appends the next queued pair to the SY ring on every turn of the service loop and drops a pending flash checksum job, counting it. No engine default changes.
- **Why:** It follows how the port DMA fills the ring while the interrupt runs. The checksum job cannot run: the ARM writes its list at DM word 0 and the SY reads it at `DM(0x941F7)`, and no rebase is known.
- **Alternatives:** Deliver only the release word (rejected: reorders the message stream). Resume the interrupt on the next pass (rejected: changes the pass model for all chips). Rebase the checksum list (rejected: a guess).
- **Impact:** `nord-sharc` (`runner/sy_service_feed.rs`), `lle_engine_run`, [lle-engine](../specs/lle-engine.md), [sy-pitch-entry-feed](../research/sy-pitch-entry-feed.md). Result: the played voice reads slot 0, `DM(0x9354A)`, which nothing writes; `--sample-pitch fw` stays opt-in.
