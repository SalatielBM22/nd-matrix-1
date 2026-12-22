### D500. Opt-in firmware wheel law for the B3 tonewheel leakage and Click Level

- **Status:** superseded by [D1152](D1152-delay-filter-and-b3-wheel-law-join-the-default.md) (the default): the law is on whenever the OS update file is readable, `--b3-wheel-law off` restores the native bleed.
- **Decided by:** research task (organ ASSUMED constants).
- **Context:** The native bleed (0.008, partners one and two octaves up, Vintage 2 = 1.5x) is ASSUMED and mixes into the B3 wheel buses, the default path included. The ARM builds the B3 weights itself ([organ-bleed-click](../research/organ-bleed-click.md)).
- **Decision:** `--b3-wheel-law on` applies the ARM's 79 x 79 leakage matrix (shift 14 / 12) and High curve to the `B3Wheels` drawbar targets, in place of the native bleed. Layer Init keeps the option. Both tables are read at setup from `NS4_WAVE_TABLES`. Default off.
- **Why:** The law equals the ARM routine (0 differing words). No hardware recording exists to justify a default flip (D22).
- **Alternatives:** Make it the default (rejected: D22, and the default would depend on a user file); fit one scale per mode (rejected: the law is not one scale); commit the tables (rejected: D128).
- **Impact:** `organ/b3_wheel_law.rs`, `b3_weights.rs`, `OrganGlobals`, `tools/arm_b3_wheel_law.py`, organ-engine 3.4.1. Default render unchanged.
