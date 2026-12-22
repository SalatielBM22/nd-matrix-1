### D20. Derived values only: no firmware bytes in the repository

- **Status:** accepted 2026-11-12
- **Decided by:** Yuri Olive (rule 6 of [AGENTS.md](../../AGENTS.md), applied to every research note since PR #80)
- **Context:** The oracle and the ARM harness read the Nord OS v1.66 images and the factory backup. These are the vendor's copyrighted binaries (`.reference/` and `target/fw_unpacked/` stay git-ignored).
- **Decision:** Only derived values are committed: addresses, routine pcs, table indices, field widths, message words, small integers, closed-form equations, constants that a unit test pins, and measured simulator output of our own probes. No firmware or sample bytes, no disassembly listings of vendor code, no unpacked images. Research notes list their sources as `(local, never committed)` and carry a Reproduce section. Unit tests use synthetic or measured fixtures. A table the code needs is committed as a closed form (for example `round(2^23 * 2^(-n/60))`) with the command that compares it with the local image.
- **Why:** Keeps the project in the interoperability and research scope of the PRD, keeps the repository small, and makes every claim reproducible from a legally owned update file.
- **Alternatives:** Commit trimmed binary fixtures (rights risk, size); keep all findings private (not reviewable).
- **Impact:** Checks that need local files are scripts under `tools/` run by hand, and `VERIFIED` tags name the command ([provenance-in-code](../../.agents/rules/provenance-in-code.md)). Data files under `docs/research/data/` are limited to the value classes above.
