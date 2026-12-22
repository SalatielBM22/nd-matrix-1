### D1187. Plugin layer overrides apply per parameter after a load

- **Status:** proposed
- **Decided by:** ymatrix1 (asked for both fixes; review pending)
- **Context:** `pianox_type/timbre/touch_{n}` and `organy_model_{n}` replace a value the program or preset stored. After a load, arming their group through any other parameter (for example Dyn Comp) wrote the values left over from before the load. TIMBRE Neutral had no host value, so the plugin could not keep it.
- **Decision:** While a load holds the group, an override applies only once it moved, or the editor wrote it, since that load (the mechanism D328 uses for levels). Neutral is a new switch, `pianox_neutral_{n}`, which wins over the timbre parameters while on.
- **Why:** A pick the user did not make after the load must not change the loaded sound. An additive switch leaves the range of `pianox_timbre_{n}` as it is, so saved automation keeps its meaning.
- **Alternatives:** Reset the override parameters to `-1` on load (writes host parameters from a load, and marks the project edited). A sixth value of `pianox_timbre_{n}` (changes the normalized value of every existing step).
- **Impact:** `program_hold/overrides.rs`, two new host parameters. A restored project counts overrides off their default as edited. The other parameters of the group still follow the host together (TD-21).
