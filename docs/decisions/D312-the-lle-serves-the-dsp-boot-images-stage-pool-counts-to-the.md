### D312. The LLE serves the DSP boot images' stage pool counts to the ARM (opt-in `NS4_LLE_BOOT_POOLS`), so `FxInstallAt` is no longer required to install the PNO chain
- **Status:** accepted
- **Decided by:** Claude (session ns4 lle boot slot counts), reviewed in the PR
- **Context:** The FX pump constructor reads `[chain head + 1]` of each DSP chain through `0xC0011B60` and allocates that many free write slots; the harness left every pool empty, the pump skipped every task and the opt-in `FxInstallAt` fabricated slots with an ASSUMED row-to-pool assignment ([b3-leslie-pump-install](../research/b3-leslie-pump-install.md) item a).
- **Decision:** (1) `Hook::PoolRead` at `0xC0228394` answers the read from the DSP boot images (`machine/pool_dm.rs`, `nord-lle::boot_pools`), enabled by `NS4_LLE_BOOT_POOLS=1` for the v1.66 image only. (2) `NS4_LLE_FX_INSTALL` stays as the fallback. (3) No default changes.
- **Why:** With it the firmware's own pump installs the 18 PNO rows (including `0x1256AD`) with no `FxInstallAt`; `fx1`, `fx2` and `pno2` are unchanged. The chain holds the same rows but placed by the firmware's counts, not the ASSUMED `5 * filled % rows` ([lle-boot-slot-counts](../research/lle-boot-slot-counts.md)).
- **Alternatives:** Keep zeroing the count (needs `FxInstallAt`); serve a hard-coded table (the words are firmware data, D128, and the images already hold them).
- **Impact:** `nord-arm/machine/pool_dm.rs`, `hooks.rs`, `nord-lle/boot_pools.rs`, `golden/fw.rs`, [lle-engine](../specs/lle-engine.md), OQ42. Open: release of a used slot, census re-run.
