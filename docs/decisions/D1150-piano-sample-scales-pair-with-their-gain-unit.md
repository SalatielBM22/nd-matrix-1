### D1150. Piano sample scales pair with their gain unit (`--piano-slew-fw`, `--firmware-piano-chain`, `--piano-smp-ring`)

- **Status:** proposed 2026-12-22
- **Decided by:** task of the parent session (fix the consumer, not the verified values); owner to confirm.
- **Context:** `--piano-slew-fw` alone rendered about 14 dB under the default and `--firmware-piano-chain` added 22 clipping factory programs ([optin-batch-measurement](../research/optin-batch-measurement.md)). The default scale 0.55 counts per level word; 0.7464 and 2.0 count per unit of SMP voice gain, which is `0.21875 x level` ([piano-optin-consumer-scales](../research/piano-optin-consumer-scales.md)).
- **Decision:** `piano/smp_unit.rs` picks the voice gain factor from the scale in use. Level unit (default, bus): a slewed voice takes the slew as an envelope shape (`1 / 0.21875`). SMP gain unit (chain, ring): every voice takes the hold gain 0.21875 and the muted extra voice is not started. Chain + slew and ring + slew are numerically unchanged. No default changes.
- **Why:** the ring switch lands within 0.29 dB of the LLE SMP lane at four velocities only with this pairing (11 to 20 dB off before).
- **Alternatives:** lower the chain constant to 0.1633 (rejected: the verified path is 0.7464, the missing factor is the SMP gain); keep the hold gain inside `--piano-slew-fw` alone (rejected: it stacks on a scale already calibrated to clips, D331).
- **Impact:** what the three switches render alone changes (D68, D358 descriptions); `piano.rs`, `piano/smp_unit.rs`, `piano/extra_voice.rs`, spec, GUI text. `render_hash` unchanged. Three factory programs clip at key release under the slew, as under `--piano-keyup-fw`.
