### D1089. Opt-in Vox vibrato depth from the program's Vox vibrato type

- **Status:** accepted.
- **Decided by:** research task.
- **Context:** The decoder read only the B3 vibrato type, so a Vox layer took its depth from it. The firmware recall holds a separate Vox type ([organ-vibrato-types](../research/organ-vibrato-types.md)).
- **Decision:** Read organ bits 133 (Vox) and 135 (Farfisa). `--vox-vibrato-program on` sets a Vox layer's mode to V1..V3 from the Vox type. Farfisa stays decode only.
- **Why:** It is an audible change for user programs, so it is opt-in.
- **Alternatives:** Change the default now (rejected: opt-in rule of the task). Add the field to the decoded struct (rejected: the stored payload already round-trips it).
- **Impact:** Default render unchanged. No factory program has a Vox layer with vibrato on.
- **Update 2026-12-22 (same PR):** opt-in `--vox-key-queue on` sends the Vox weights of a key in the firmware queue order ([organ-vox-queue](../research/organ-vox-queue.md)) instead of a fixed delay per slot. It is opt-in because it changes the attack on most keys; the default render is unchanged.
