### D1202. No SIMD across racks; the reverb wrapper runs as a flat two-channel kernel

- **Status:** proposed.
- **Decided by:** pending (owner).
- **Context:** Heavy presets miss the block deadline (#691). The block render ([D1097](D1097-block-render-with-fx-jobs.md)) allows several racks in one SIMD instruction.
- **Decision:** Do not compute several racks in one SIMD instruction. Run the wrapper of the firmware multi-tap reverb as a flat kernel on both channels of one rack, bit identical, without intrinsics. Keep the generated wrapper as the test reference.
- **Why:** [fx-chain-simd-691](../research/fx-chain-simd-691.md): one lane per rack is 1.33x on the reverb at seven racks of one type, about 8 % of a worst case block at most, under the 10 % stop rule. The flat wrapper is 1.47x on the reverb for any number of racks: 9.7 % fewer instructions in `worst`, 13.1 % in `typical`.
- **Alternatives:** One lane per rack for the whole reverb (needs split FX jobs, a type and phase check and grouped workers); lanes on the flat wrapper only (little left to gain); `std::arch` or a SIMD crate (not needed for two lanes); a flat core as well (follow-up).
- **Impact:** `fx/fw_rvbm_flat.rs`, `fx/fw_ext40.rs`, [effects-and-routing](../specs/effects-and-routing.md) section 2.12. Supersedes nothing.
