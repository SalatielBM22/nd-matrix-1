### D1105. The amp drive stage seeds its phase where the chip's glide stops

- **Status:** proposed.
- **Decided by:** OQ38 task, started by the owner 2026-12-22 ("Start OQ38").
- **Context:** The port was silent at `kAmpDrive` 127: it seeded the smoothed phase at exactly 1.0, which overflows the routine's `FIX BY 31`.
- **Decision:** Seed `min(v / 127, 0x3F7FFF94)`.
- **Why:** The ARM writes the target only and the oracle glide stops at that word ([fx-amp-drive-127](../research/fx-amp-drive-127.md)).
- **Alternatives:** Opt-in switch (rejected: the old output was a port bug, not a model choice). Saturate the port's `FIX` (rejected: the chip runs with `ALUSAT` clear).
- **Impact:** Output changes only for a stage built at drive 127, which was silent. No factory program. `render_hash` unchanged.
