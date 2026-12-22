### D425. The library note-on fault is the frozen tick word in injected IRQs plus an abandoned handler

- **Status:** proposed (renumber on merge; numbers D425 to D429 assigned by the main session (2026-12-21)).
- **Decided by:** research/implementation task (`claude/inspiring-keller-1siia6`); no default changes, so no owner approval needed.
- **Context:** D371 left a fault at tick 557 with `NS4_FLASH_NOTE=60` unexplained.
- **Decision:** Cause: the sample voice update waits on the tick word, frozen inside injected IRQs (`irq_tick_step` 0), so the handler hits its 2,000,000 instruction cap; `call_preserving` leaves level 2 and the DSR flag set, every later ISR early-exits, and the main loop dispatches at level 2 with null rings until it jumps through a ROM word. Add `Machine::irq_unfinished` (handlers abandoned at their cap). The model default stays 0; `irq_tick_step = 1` is opt-in.
- **Why:** Evidence is a stack dump, a per-tick kernel state log and a run with the fix (3b); the fault is an LLE modelling gap, not a library object.
- **Alternatives:** Flip `irq_tick_step` by default (changes every golden hash, owner approval needed); restore memory after an abandoned handler (hides the symptom).
- **Impact:** `nord-arm/machine/boot.rs`, `mod.rs`, snapshot testkit; [lle-flash-reads](../research/lle-flash-reads.md) 3b. Test: `a_timer_handler_that_does_not_return_in_its_budget_is_counted` (failed to compile first).
