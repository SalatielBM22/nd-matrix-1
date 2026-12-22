### D1121. `lle_golden` takes the program's tempo from `NS4_LLE_TEMPO_BPM`, default unset

- **Status:** proposed 2026-12-22.
- **Decided by:** pending (task from the main session, OQ87).
- **Context:** The golden path replays a boot log from a 120 BPM program, so its Master Clock ignores the program's tempo.
- **Decision:** `NS4_LLE_TEMPO_BPM=<30..300>` sends one `DM(0xB016E)` write of PNO core 1 after the boot stream; unset, nothing changes.
- **Why:** That is the ARM's only tempo write, with a verified word law ([pump-clock-writer](../research/pump-clock-writer.md)).
- **Alternatives:** Read the tempo from a `.ns4p` in `lle_golden` (rejected: it loads no program file). Recapture the boot log per program (rejected: minutes per program).
- **Impact:** `golden/tempo.rs`, fingerprint part `tempo` only when set, [lle-engine](../specs/lle-engine.md). Default pins unchanged.
