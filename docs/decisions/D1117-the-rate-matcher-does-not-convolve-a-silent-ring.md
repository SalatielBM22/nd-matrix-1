### D1117. The rate matcher does not convolve a silent ring

- **Status:** proposed 2026-12-22
- **Decided by:** pending (owner).
- **Context:** A silent FX chain ran both rate matcher FIRs over rings of zeros (issues #691, #654).
- **Decision:** `RateMatch` counts how long each ring stays non-zero and returns `+0.0` for a ring of `+0.0`. On by default, no switch.
- **Why:** The sum starts at `+0.0` and adds products with `+0.0`, so the result is the same bit for bit. It takes 17 % of the instructions off `idle` after the amp stage skip ([fx-idle-skip](../research/fx-idle-skip.md)).
- **Alternatives:** Skip the whole matcher (its phase and stage calls must still advance).
- **Impact:** `fx/fw_rate_match.rs`, [effects-and-routing](../specs/effects-and-routing.md).
