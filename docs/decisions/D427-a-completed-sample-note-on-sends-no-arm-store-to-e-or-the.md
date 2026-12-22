### D427. A completed Sample note-on sends no ARM store to `e` or the step word

- **Status:** proposed (renumber on merge; numbers D425 to D429 assigned by the main session (2026-12-21)).
- **Decided by:** research/implementation task (`claude/inspiring-keller-1siia6`); no default changes, so no owner approval needed.
- **Context:** D371 found 0 stores but the note-on faulted, so a played note was unshown.
- **Decision:** Record the f2 minus f3 difference (28,662 against 28,639 chip 3 messages) and the 23 store addresses.
- **Why:** Consistent with a DSP-side writer (D176, D196), not proof: one note, one program, ASSUMED placement and ids.
- **Alternatives:** Claim D196 closed (not shown).
- **Impact:** [lle-flash-reads](../research/lle-flash-reads.md) 3c. Evidence only.
