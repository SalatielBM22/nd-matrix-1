### D428. The writer of the Sample pitch entry `e` stays open: the SY ISR hangs in the flash service loop in the engine

- **Status:** proposed (renumber on merge; numbers D425 to D429 assigned by the main session (2026-12-21)).
- **Decided by:** research/implementation task (`claude/inspiring-keller-1siia6`); no default changes, so no owner approval needed.
- **Context:** D371 served the library; the next step was to trace SY-side stores to `DM(0x9354A..0x935EA)` and `DM(0x9242D)` during a completed note-on.
- **Decision:** Add the opt-in `lle_engine_run --trace-sy-store ADDR:LEN` (core store watch on the SY node), `--boot-gpio-ready`, `--boot-budget N`. Record the result: with the library boot stream the SY chip faults at tick 0 (`interrupt 17 not finished in 2000000 steps`, pc `0x1c0874`) in the ARM-claimed flash service loop, so no note reaches the SY. Writer open. No native default changes.
- **Why:** A trace that shows 0 writes with a hung ISR proves nothing about the DSP side; recording the blocker is the honest result.
- **Alternatives:** Force-release `DM(0x93DF6)` in the engine (would change the model without evidence); claim the writer is the SY DMA (not shown).
- **Impact:** [lle-flash-reads](../research/lle-flash-reads.md) 3d; follow-up: deliver the release message to an ISR waiting in the service loop, then rerun the trace. A native `with_pitch_entry` needs that service to finish and the voice update to run on real tables.
