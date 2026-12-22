### D477. Organ lookup tables are built once per process and shared

- **Status:** proposed 2026-12-22 (renumber on merge). Output bit-identical.
- **Decided by:** performance task (#691, #654).
- **Context:** Every `OrganLayer::new` (three per engine: two layers and the rotary bus) built the same tables again: 91 B3 wheel tables of 129 points from 12 harmonics each, the 4096-point tonewheel x table and the Vox band-limited step table. They depend on no sample rate and no setting. The wheel tables alone were about a quarter of the instructions of a warm `Stage4Engine::new`.
- **Decision:** Keep one copy of each per process in a `OnceLock<Arc<..>>` (`shared_wheel_tables`, `shared_x_table`, `shared_blep_table`), filled by the first constructor. The banks hold an `Arc`.
- **Why:** Read-only data. The audio path reads through the same single pointer as with `Box`; it neither builds nor locks. Warm construction: about 15 ms to 11 ms, 186 to 177 allocations, 13.86 to 13.66 MB at 48 kHz.
- **Alternatives:** `const` tables (rejected: they need `cos`, `sin`, `powf`); generated source files (rejected: `libm` differs between platforms, and derived dumps are not committed, D128).
- **Impact:** `organ/{b3_wheels,firmware_bank,vox_shaper,vox_bank}.rs`, [organ-engine](../specs/organ-engine.md).
