### D455. `lle_engine_run --fx-reverb` runs a firmware-installed reverb in FX Core1 as an opt-in, with a dry reference

- **Status:** proposed (renumber on merge; D455 to D459 reserved for the Gate 2a task; the owner has not decided). Default off, default digests unchanged.
- **Decided by:** Gate 2a task (`ns4-lle4`).
- **Context:** The unified engine could not enable any effect: the served pool sizes, the pump host and the unit edit were wired into the golden harness only.
- **Decision:** `nord_lle::fx_effect::FxEffect` and `lle_engine_run --fx-reverb off|0..=11`. `off` serves the pool sizes and runs the pumps; a type also sends `kRvbType` to the FX Core1 units (L0, 1, 2, 4, 5) only. Numbers: [lle-engine-fx-effect](../research/lle-engine-fx-effect.md).
- **Why:** The `off` run makes dry against wet differ by the edit alone. Leaving the organ units (PNO core 1) and FX Core2 units out keeps the tone chip bit-equal to dry.
- **Alternatives:** Make it the engine default (rejected: the pump schedule is ASSUMED and the routing is not the hardware's); read the golden harness variables in `LleEngine` (rejected: several variables and no dry reference); edit all 12 units (rejected: also changes the tone chip).
- **Impact:** `crates/nord-lle/src/{fx_effect.rs,fx_unit_edit.rs,fx_install_at.rs}`, `crates/nord-lle/tests/fx_effect.rs`, `lle_engine_run`, [lle-engine](../specs/lle-engine.md), [ROADMAP](../ROADMAP.md), `.beans/ns4-lle4`.
