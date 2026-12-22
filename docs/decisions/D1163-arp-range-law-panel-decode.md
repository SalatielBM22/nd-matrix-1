### D1163. Under the ARM RANGE law the panel decode and encode use the ARM positions too

- **Status:** proposed 2026-12-22.
- **Decided by:** pending (the user asked for the fix; follow-up of D1125).
- **Context:** D1125 mapped a panel range to the ARM positions only in the walk. STORE still wrote `thirds * 127 / 9`, so 2 octaves reloaded at position 5.
- **Decision:** With the law on, a stored raw shows as `(k / 4) * 3 + [0, 1, 2, 2][k % 4]` thirds (max 9), STORE writes `8 k` for an edited range, and `set_arp_range_law` re-reads an unedited range.
- **Why:** The old scale cannot round-trip: no raw means both 3 octaves on the ARM (64..71) and 6 thirds on the linear scale (78..91).
- **Alternatives:** Change only STORE (rejected: 3 octaves reads back as 5 thirds). Decode by the law at load only (rejected: tools switch the law on after loading).
- **Impact:** `synth/arp_pool.rs`, `synth/arp.rs`, `synth_params_arp.rs`, `synth_params_export.rs`, `render_opts.rs`, [synth-engine](../specs/synth-engine.md). Default unchanged.
