### D105. The SY pitch entry writer is still not found; the table index is the voice number; `--sample-pitch fw` stays opt-in

- **Status:** accepted 2026-11-15
- **Decided by:** Yuri Olive (follow-up task from the parent session; evidence [sy-pitch-entry-writer](../research/sy-pitch-entry-writer.md) section 6)
- **Context:** D89 left the writer of the 16-bit entry `e` at `DM(0x9354A + index)` open and listed follow-up checks (pool of slot objects, allocator, SHARC ISRs, other members).
- **Decision:** (1) The pool object index is allocated at note-on by `0xC01E31C8` (stores at `0xC01E3AB8..`), and equals the voice number; the pool stride is `0x20`. (2) No ARM message, literal, packer or SY / SMP store writes the window in any run here (cold boot, load, bind, note on / off, pitch bend, mod wheel, sustain). (3) The SHARC ISR sweep is blocked by the unmodelled ring refill; the replay of the ARM initialisation script is the next step and is recorded, not done. (4) `--sample-pitch fw` stays opt-in; no engine change, no golden or `render_hash` moves.
- **Why:** D22 needs the written value verified end to end; no written value exists to port. The step model stays within 0.5 % of the semitone law.
- **Alternatives:** Invent the missing refill path in the harness (rejected: would restate the model); flip the model (rejected, as D65 / D89).
- **Impact:** Docs only (research section 6, OQ22, TD-08, ROADMAP, audio-remaining row 2); no code, test or render change.
