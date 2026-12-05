# Piano level: SMP stroke to DAC word on the firmware path against the native scales (OQ20)

- **Checked:** 2026-12-05
- **Sources (local, never committed):** the runs already recorded in [piano-bus-convention](piano-bus-convention.md) s2b (SMP post stage through the audio interrupt, `sharc-ref`), [piano-receiver-scale](piano-receiver-scale.md) s1, s5 (FX Core1 pass in `sharc-org`, ARM master level sender `tools/arm_master_level.py`), `smp_voice.rs` (bit-exact against the SMP image), [piano-downstream-level](piano-downstream-level.md).
- **Question:** Does `--firmware-piano-bus` (sample scale 0.5, "a bus word is a fraction of `2^31`") equal the level the real firmware produces from an SMP stroke at the DAC word, within a stated tolerance, so that it can become the default (OQ20)?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. Result

**It does not. The flag is 3.48 dB under the firmware path and the legacy default is 2.65 dB under it, so the flag moves the engine 0.83 dB away from the verified path. No flip.**

| Stage | Firmware | Tag |
|---|---|---|
| SMP voice -> bus | `bus += (y << 17) * gain >> 31`; full-scale stroke `y = 8191` at unity gain is `0.49994` of Q31 | VERIFIED (`smp_voice.rs`, bit-exact against the DSP image) |
| SMP post stage -> ring | `ring = bus * 2^-29`, unity after the 100-interrupt gate fade | VERIFIED (run) |
| Ring -> FX master buffer | copy with a NaN guard, no multiply; master IIR unity | VERIFIED (listing, run) |
| FX output stage -> DAC word | `x * DM(0xB6518) * DM(0xB651A)`, `DM(0xB651A) = 0.1866`, `DM(0xB6518) = (volume / 127)^2 * taper = 1.0` at the defaults; word `fix(clip(2 x, 0.999)) * 2^31` | VERIFIED (run; the ARM sender run `tools/arm_master_level.py`); that the hardware fires the default volume event at start-up is ASSUMED |
| Whole path | a stroke sample `u = y / 8192` at voice gain `g` reaches the DAC as **`4 * 0.1866 * u * g = 0.7464 u g`** of `2^31` | VERIFIED arithmetic on the rows above (composition of three measured stages; not one co-simulated run) |

The `2^31`-is-full-scale reading of `firmware_bus_scale` stops at the bus word (`0.5 u g`). The receiver then multiplies by `2 * 0.1866 * 4 = 1.4928` on the way to the DAC word, so the reading omits a factor of 3.48 dB (D39). The tolerance for a default flip was set at 1 dB (the spread of the clips at transcribed velocities is about 2 dB, D79).

Native scale against the firmware DAC fraction, same stroke sample and gain (test `piano/bus_gap.rs`, six samples from `y = 8191` at unity to `y = -3000` at 0.625, the gap is constant because every stage is linear):

| Native scale | Value per `u g` | Gap to the firmware path | Within 1 dB |
|---|---|---|---|
| legacy (`LEGACY_SAMPLE_SCALE`, default) | 0.55 | -2.65 dB | no |
| `--firmware-piano-bus` (`FIRMWARE_SAMPLE_SCALE`) | 0.5 | **-3.48 dB** | no |
| `--firmware-piano-chain` (`receiver_path_sample_scale`) | 0.7464 | 0.00 dB | yes (by construction) |

## 2. Why the flag stays opt-in and the chain is untouched

- Flipping `--firmware-piano-bus` would make the default 0.83 dB quieter and 3.48 dB under the verified firmware path: a change away from the evidence, so the D22 test (a verified path that brings the engine closer) is not met.
- The scale that does equal the firmware path is `--firmware-piano-chain` (0.7464). It stays opt-in: the two clips disagree by 22 dB (D72) and the transcribed-velocity runs read it at +1.0 dB RMS (D79). Deciding that is outside this change (owner instruction: chain and slew stay opt-in).
- The ASSUMED receiver convention of `piano/downstream.rs::BUS_FULL_SCALE` is therefore refuted as a description of the DAC word: `2^31` is the full scale of the bus word, but the DAC word of a bus word `w` is `0.3732 * (w * 2^-29)` of `2^31`, i.e. `1.4928 w / 2^31`.

## 3. Not covered

- One co-simulated run from an SMP stroke through the SMP image, the ring and the FX image to the DAC word (the SMP and FX units run in separate oracles; the LLE sessions own the joint model). The composition above uses each stage's own run and the linearity of the path (`0.24998` of `0.25` after the master IIR, `0.1869` vs `0.1866`, [piano-receiver-scale](piano-receiver-scale.md) s1).
- The start-up volume event (`DM(0xB6518)` stays 0 until it fires) and the 25 dB spread between piano and organ clips under the common path (s6.3 there).

## Implications

- OQ20's receiver question is answered for the arithmetic: bus word `w` to DAC fraction is `0.3732 * 2^-29 w * 2`, so the native sample path at 0.5 or 0.55 is 3.48 or 2.65 dB under the firmware's path. Which gain the engine should carry is now a question about the hardware clips (recording level), not about the firmware.
- `--firmware-piano-bus` has no default prospect; it stays an opt-in for A/B listening.

## Follow-ups

1. A single-note hardware recording at a known level would decide between the legacy 0.55 and the chain 0.7464 (D79).
2. A joint SMP + FX co-simulation (LLE) to replace the composition by one run.
