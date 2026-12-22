### D1114. A silent firmware amp stage at a fixed point is skipped

- **Status:** proposed 2026-12-22
- **Decided by:** pending (owner).
- **Context:** After D1098 the amp stage is the largest cost of a never-fed chain (issues #691, #654).
- **Decision:** `FwAmpStage` skips a `+0.0` block while its cabinet history is all zero and the last such block left the drive context unchanged. On by default, no switch.
- **Why:** A fixed point gives the same output and state bit for bit, without a closed form. It takes 15 % of the instructions off `idle` ([fx-idle-skip](../research/fx-idle-skip.md)).
- **Alternatives:** A level threshold (not bit identical); leave the stage running (no gain).
- **Impact:** `fx/{fw_amp_idle,fw_amp_stage,fw_cabinet}.rs`, [effects-and-routing](../specs/effects-and-routing.md). Scenarios with fed chains are unchanged.
