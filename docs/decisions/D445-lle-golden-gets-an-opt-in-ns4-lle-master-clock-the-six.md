### D445. `lle_golden` gets an opt-in `NS4_LLE_MASTER_CLOCK`: the six silent arpeggiator programs sound; the boot-log replay steps them at 120 BPM

- **Status:** proposed (renumber on merge).
- **Decided by:** Claude, per D22; no default change.
- **Context:** D390 left 6 arpeggiator programs silent. `lle_engine_run --master-clock` sounds them; `lle_golden` had no Master Clock return.
- **Decision:** `NS4_LLE_MASTER_CLOCK=1|true|yes` (default off) makes `run_engine` turn on `return_feed::Feed::master_clock` through `World::master_clock()`. The firmware fingerprint gets a `master_clock` part only when set. `tools/lle_arp_census.py` writes [lle-arp-census.csv](../research/data/lle-arp-census.csv). Result ([lle-arp-census](../research/lle-arp-census.md)): 6 of 6 sound, six more rows than D390. The golden arp steps at 120 BPM (boot-log replay); with `--keep-boot-ports` it matches the native step (OQ87).
- **Why:** it is the stand-in `lle_engine_run` already uses, ported with no new firmware knowledge.
- **Alternatives:** make the feed the default (rejected: ASSUMED stand-in, would change the pins); switch the golden path to the real recall for the tempo (not done: changes every golden world, separate work).
- **Impact:** `golden/master_clock.rs`, a `World` method, one fingerprint part, one tool, tests, a research note, one data file, spec, OQ87 and ROADMAP lines. No audio, golden digest or native default changes.
