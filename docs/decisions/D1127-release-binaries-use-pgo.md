### D1127. Release binaries are built with PGO; the release profile stays without LTO

- **Status:** proposed.
- **Decided by:** pending (owner).
- **Context:** The worst `ns4 bench` scenario is over the block deadline (issues #691, #654). The workspace has no `[profile.release]`.
- **Decision:** `release.yml` trains a profile per job on synthetic programs (`tools/pgo_release.py`) and builds every shipped binary with `-Cprofile-use`. `[profile.release]` and panic behaviour stay as they are.
- **Why:** About 9 % fewer instructions per block with bit identical `ns4 bench` and `render_hash` output. LTO and `codegen-units = 1` stayed within 1 % on average ([release-lto-pgo](../research/release-lto-pgo.md)).
- **Alternatives:** fat LTO with one codegen unit, with or without PGO (rejected: 2 to 3 % on top of PGO, much longer builds, and the plugin cdylib gets no LTO); commit a profile (rejected: it goes stale and is a binary blob); train on one dependency graph (rejected: the GUI and plugin silently ignore it).
- **Impact:** `tools/pgo_release.py`, `.github/workflows/release.yml` (timeout 60 minutes), [RELEASING](../RELEASING.md). Code outside the training may be optimized as cold.
