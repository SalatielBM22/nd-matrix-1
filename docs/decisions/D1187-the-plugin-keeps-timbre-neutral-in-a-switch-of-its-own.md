### D1187. The plugin keeps TIMBRE Neutral in a switch of its own

- **Status:** proposed
- **Decided by:** ymatrix1 (asked for the fix; review pending)
- **Context:** `piano_timbre` and `pianox_timbre_{n}` hold Soft to Dyno 2 only, so a Neutral pick in the plugin's Modern UI wrote nothing and did not stick.
- **Decision:** A new switch per layer, `pianox_neutral_{n}`. It wins over the timbre parameters while on; a timbre pick turns it off.
- **Why:** An additive switch leaves the range of `pianox_timbre_{n}` as it is, so saved automation keeps its meaning.
- **Alternatives:** A sixth value of `pianox_timbre_{n}` (changes the normalized value of every existing step).
- **Impact:** `nord-plugin` `piano_params.rs`, `editor/{map_area,readback}.rs`, two new host parameters, `param-ids.snapshot`. It follows the per-parameter hold like every other parameter.
