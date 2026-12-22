### D1161. v0.1.15 ships with the firmware-derived tables still tracked; the migration follows in its own release

- **Status:** accepted 2026-12-22
- **Decided by:** the repo owner (session 2026-12-22); measurements in [firmware-derived-data-inventory](../research/firmware-derived-data-inventory.md), "Default sound without the update file"
- **Context:** The [pre-release checklist](../RELEASING.md) asks for embedded firmware data to be loaded at runtime before a public release tag (D128). Measured on 2026-12-22, most remaining groups change a default sound for a user without the OS update file, and files outside `tools/fw-derived-baseline.txt` hold firmware words too.
- **Decision:** `v0.1.15` ships as is. The migration moves to a release of its own, with a first-run step that asks the user for their update file. This covers `v0.1.15` only. D128 stands.
- **Why:** Migrating before the tag would change default sound for users without the file and would still leave firmware words in the tree.
- **Alternatives:** Migrate before the tag with engine-model fallbacks (rejected: audible changes); the same with closed forms and made-up Vox phases as stand-ins (rejected: smaller changes, still not identical).
- **Impact:** The checklist item stays open. The `v0.1.15` tree and binaries hold the tables, and history keeps them. Follow-up: bean `ns4-u8o2`. No code change.
