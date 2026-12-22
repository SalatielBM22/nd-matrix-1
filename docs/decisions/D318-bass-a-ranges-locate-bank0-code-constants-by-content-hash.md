### D318. Bass `A` ranges locate `bank0_CODE` constants by content hash instead of `OS_V168`

- **Status:** accepted 2026-12-17
- **Decided by:** agent (following `ns4-13us` #5 and [os-version-agnostic-loading](../research/os-version-agnostic-loading.md) s5)
- **Context:** `docs/research/data/bass-fw-install-delta.csv` has 53 `A` ranges (including unaligned offset `0x444187`) that previously relied on `dm_text::OS_V168` (`+0x368` / `+0x3A0` per-region shift table), which does not generalise to future OS updates.
- **Decision:** Store the 64-bit polynomial rolling hash as the 5th field on each `A,addr,count,offset,hash` line and resolve all 53 ranges via `dm_text::dm_image_text_by_hash` / `find_ranges_by_hash` over every byte offset of `bank0_CODE`. Keep `OS_V168` as a cross-check.
- **Why:** Rodata inside one image moves by multiple different deltas, whereas content hashes over every byte offset locate all 53 ranges (including unaligned ones) in a single version-agnostic pass without storing any firmware bytes (D20, D128).
- **Alternatives:** Maintaining a per-OS `Shift` table for every new OS release (rejected: breaks on every future OS update).
- **Impact:** `crates/nord-core/src/dsp_image/dm_text.rs`, `crates/nord-core/src/organ/b3_bass_fw/image.rs`, `docs/research/data/bass-fw-install-delta.csv`.
