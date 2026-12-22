### D1125. Under the ARM RANGE law a panel range maps to the ARM's positions, not the old thirds scale

- **Status:** proposed 2026-12-22.
- **Decided by:** pending (task from the main session, OQ71).
- **Context:** `--synth-arp-range-law` (D1083) converted a panel range with `thirds * 127 / 9`, so 2 octaves landed on position 5 and played one extra note.
- **Decision:** `k = 4 * (thirds / 3) + [0, 1, 3][thirds % 3]`, `raw = 8 k`. Only with the law on.
- **Why:** The ARM has four positions per octave ([arp-range-law](../research/arp-range-law.md)); whole octaves are then exact.
- **Alternatives:** Give the engine 13 detents (left open: it changes the panel and the preset model). Map two thirds to the half position (rejected: no evidence either way, 3 keeps the engine's two thirds apart from the half).
- **Impact:** `synth/arp.rs`, `synth/arp_pool.rs`, [synth-engine](../specs/synth-engine.md). Default unchanged. The fractions are ASSUMED.
