# Ring Mod carrier frequency from the firmware routine

- **Checked:** 2026-12-20
- **Sources:** `crates/nord-core/src/fx/fw_mod1_rest.rs` (`FwMod1Rest`, the port of `0x1239D0`, VERIFIED 500 of 500 against the SHARC oracle, [fx-mod-types](fx-mod-types.md) s7), table `RM_RATE_128` (128 of 128 against the ARM boot words), `FIRMWARE_FRAME_RATE_HZ = 43,402.34375` (`organ/lane_mix.rs`); test `fx::mod1_rate::carrier_tests`.
- **Question:** OQ21 left the frames-per-call factor of the Ring Mod phase increment open, so the absolute carrier of the RATE knob was `ASSUMED` (1.2 Hz at the lowest value, 1.3 kHz at the top, a factor 2 guess). What is the carrier in Hz?

## 1. Method

The ported routine is run on its own words with `exact_laws` (the 128 entry table), at `fs = FIRMWARE_FRAME_RATE_HZ` (no rate scaling), the ring modulator full wet, and a constant input of 0.5 on both channels. The output is `0.5 sin(phase)`, so its zero crossings count twice the carrier. No oracle or ARM run is needed: the port is the oracle-exact routine.

## 2. Result

The carrier equals `word x F / 2^32` Hz (32 bit phase, one phase step per frame: the routine takes a block of two frames and steps the phase per frame, so there is no halving):

| `v` | word | `word F / 2^32` Hz | measured Hz | measured / law |
|---|---|---|---|---|
| 1 | `0x3B700` | 2.460 | 2.483 | +0.9 % |
| 31 | `0x139D00` | 12.989 | 12.917 | -0.6 % |
| 67 | `0x906200` | 95.620 | 95.000 | -0.6 % |
| 73 | `0xC96100` | 133.367 | 131.000 | -1.8 % |
| 97 | `0x2FA1200` | 504.694 | 496.000 | -1.7 % |
| 127 | `0xFB63B00` | 2663.79 | 2616.50 | -1.8 % |

22 values (`v = 1, 7, ... , 127`) in all; the ratio is +0.9 % at the bottom, about -0.7 % from `v = 31` to `67` and a constant -1.8 % from `v = 73` up. The lowest carrier by the law is 2.33 Hz (`v = 0`), the highest 2.66 kHz. The old assumption (1.2 Hz to 1.3 kHz) was a factor 2 low.

## 3. Open

- The -1.8 % step at `v = 73` is not explained (the port is bit exact, so it is a property of the routine, for example a phase quantisation; the 11 knot laws are not involved with `exact_laws`).
- `v = 0`: the port's carrier stays at a constant phase (output = input). The table word is `0x38400` like its neighbours; the cause is open (OQ82).
- The test is a deterministic port measurement, not a hardware clip: no recording of the knob end stops exists.

## Implications

`RING_MOD_CARRIER_RANGE_HZ` is `2.33 Hz .. 2.66 kHz`, built from the table word and `F`; the plugin host parameter `mod1_rate` keeps `0.1..20 Hz` (`param-ids.snapshot`) and the additive `mod1_carrier` (`2 Hz..2.7 kHz`) carries the Ring Mod pitch, see [effects-and-routing](../specs/effects-and-routing.md).
