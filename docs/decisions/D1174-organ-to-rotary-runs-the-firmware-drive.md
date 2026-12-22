### D1174. Organ `To Rotary` runs the firmware drive under `--fx-clean-drive`

- **Status:** proposed 2026-12-22
- **Decided by:** task of the coordinating session (census ports, opt-in only); the repo owner reviews, no default flip.
- **Context:** under amp type 7 the organ unit installs `0x125371`, the copy of the no amp drive `0x12500A`; synth and piano units install a no drive routine ([fx-clean-drive](../research/fx-clean-drive.md) s1). D1145 left the organ on the engine `tanh` because the chain could not tell the layers apart.
- **Decision:** the engine marks chains 0 and 1 as organ units. With `FirmwareFx::clean_drive` on, those chains run the firmware drive on `To Rotary`, also when `to_rotary_no_drive` is set.
- **Why:** it is the routine the ARM installs, and the port already matches the LLE. The bypass of D1096 rests on the synth and piano evidence only.
- **Alternatives:** a new flag (rejected: same routine, same switch); apply the bypass to organ layers too (rejected: the organ unit has a drive stage).
- **Impact:** `crates/nord-core/src/fx/{mod,fw_clean_drive_stage}.rs`, `engine/mod.rs`, [effects-and-routing](../specs/effects-and-routing.md). Narrows D1096.
