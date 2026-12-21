# OQ20: why native `--piano-slew-fw` sits 11.7 dB under the LLE SMP lane

- **Checked:** 2026-12-20
- **Sources (local, never committed):** the M2 run of [piano-oq20-lle-velocities](piano-oq20-lle-velocities.md) (PR 992; `lle_golden --scenario smp-key`, `Astoria Grand`, note 60, velocities 32 / 64 / 100 / 127, `ticks=6000`, `tools/piano_oq20_velocities.py`), the factory backup `Nord Stage 4 Factory Restore RevK v1.66.ns4b`. Code: `piano/downstream.rs`, `piano/slew_voice.rs`.
- **Question:** which factor makes the slewed native level 11.6 to 11.7 dB under the LLE SMP lane at every velocity (stroke level, rate word, or the unit of the bus)?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. Short answer

| Item | Result | Tag |
|---|---|---|
| Stroke level, rate word | **Not the cause.** The gap has a 0.10 dB spread over velocity 32 to 127 ([piano-oq20-lle-velocities](piano-oq20-lle-velocities.md)); a level or rate error would move with velocity | VERIFIED (run) |
| Unit of the SMP lane | **The cause of 11.2 of the 11.7 dB.** The LLE SMP lane is the post stage ring, `bus * 2^-29` (VERIFIED, [piano-bus-convention](piano-bus-convention.md) s2b), and a bus word is `(y << 17) * g`, so the ring reads `2.0` per `y / 8192` and unit gain. The native sample path reads `0.55` (legacy) per unit: `20 log10(2 / 0.55) = 11.21 dB` | VERIFIED (derived, test `ring_scale_is_the_bus_shift_times_the_ring_word`) |
| Residual | **+0.41 to +0.50 dB** (LLE minus native, four velocities, 0.10 dB spread) after the unit is matched. Not explained: it does not depend on velocity, so it is not the level model; the candidates (slew update clock `43,402.34 / 2` Hz ASSUMED, sample interpolation, held window phase) were not separated | EMPIRICAL |
| Opt-in | `--piano-smp-ring` (`PianoLayer::smp_ring_scale`) reads the sample path as the ring float (`2.0`). With `--piano-slew-fw` the native held RMS lands within 0.50 dB of the LLE SMP lane at all four velocities | VERIFIED (run, `data/piano-slew-ring-gap.json`) |
| Not claimed | That a 13 dB stage was found, or what the "post stage" is: PR 992 M3 shows the ring at -96 dBFS without the tap, so the ring-to-DAC question stays open. The host lane is 2.9 dB under the ring-scaled native (3.4 dB under its own SMP lane): the verified FX path (`0.3732`, [piano-receiver-scale](piano-receiver-scale.md) s1) would put the host 8.6 dB under the ring, so the LLE host is about 5 dB hotter than that path predicts. That is the open item | EMPIRICAL |

The unit mismatch accounts for the 11.7 dB between native slew and the LLE SMP lane; the hardware 13 dB of OQ20 is not explained by it. The native engine unit (0.55 or 0.5 per `y / 8192`) is a calibration to the clips (D331), the firmware ring is `2.0`.

## 2. Reproduce

```text
ns4 render-patch "Program/Bank A/Astoria Grand.ns4p" --backup <v1.66 backup> --note 60 --velocity V --frames 24000 --hold 15000 --piano-slew-fw --piano-smp-ring --wav nat_ring_vV.wav
uv run python tools/piano_oq20_velocities.py ...   (compare_pair against lle_vV/smp-key_6000_smp.wav)
```

Held RMS difference, LLE minus native `--piano-slew-fw --piano-smp-ring` (dB):

| Velocity | SMP lane | host |
|---:|---:|---:|
| 32 | +0.50 | -2.86 |
| 64 | +0.44 | -2.89 |
| 100 | +0.47 | -2.92 |
| 127 | +0.41 | -2.88 |

Data: [piano-slew-ring-gap.json](data/piano-slew-ring-gap.json) (derived numbers only, D20).

## Implications

- The native default stays the calibrated level (D331, D22): `--piano-smp-ring` is a measurement mode that puts the native engine on the LLE SMP lane for A/B work, not a hardware claim about the DAC.
- Left open here: the 0.4 to 0.5 dB residual and the ring-to-host gain (LLE host about 5 dB hotter than the verified `0.3732` path).

## Follow-ups

1. Separate the residual: render with the slew update clock at the LLE value, and a constant held note without the interpolation.
2. Run the host lane with the verified FX path alone (no program FX) to see whether the +5 dB is the FX program or the master stage.
