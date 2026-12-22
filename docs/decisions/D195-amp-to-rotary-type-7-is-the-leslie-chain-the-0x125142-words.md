### D195. Amp To Rotary (type 7) is the Leslie chain; the `0x125142` words are ROM; no port until the D190 install is found

- **Status:** proposed 2026-11-21
- **Decided by:** the amp-lp24 follow-up session ([amp-types-789](../research/amp-types-789.md) s8); the owner reviews.
- **Context:** D188 / D193 left "model `0x125142` and find its word source" for To Rotary.
- **Decision:** `0x125142` reads PM `0x9437A`, the fixed fs/4 Butterworth ROM table already verified in [fx-dsp-map](../research/fx-dsp-map.md) s6, so its words are found. The type 7 install differs from type 8 in 42 chain rows / constants (`0x125371`, `0x121BBA`, `0x1247CE`, `0x12478F`, `0x122857`, `0x124E0B`, `0x125142`): To Rotary is the Leslie chain, not one routine. No port; the D190 / OQ42 install of the element words is the single unlock. Also fixed the D176 reference in `fx/fw_rate_match.rs` (D180).
- **Why:** a bank port feeds nothing and has no hardware clip to check; the element words, state and ring are unobtainable (D172, D190).
- **Alternatives:** port the bank alone opt-in (rejected: no audible effect, wiring unverifiable); wait for hardware clip (needed anyway).
- **Impact:** `docs/research/amp-types-789.md` s1, s8, follow-ups; no code change besides the doc comment.
