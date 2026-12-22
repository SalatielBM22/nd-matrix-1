# `kRvbColor` on the Spring reverbs (`kRvbType` 0, 1)

- **Checked:** 2026-12-22
- **Sources (local, never committed):** OS v1.66 update (`bank0_CODE.bin`, `bank0_SRAM.bin`, FX core 2 flat SRAM), the `unicorn` ARM harness (`tools/fx_clients.py`, `tools/arm_edit_capture.py`), the `sharc-fx` oracle. Committed: derived words only.
- **Question:** OQ21c: which words do Dark and Bright write on the Spring reverbs, where are they in the `FwReverb` context, and does the port reproduce them?

## 1. Short answer

| Result | Tag |
|---|---|
| Dark and Bright write `c[12..=16]` (the output filter) on both types; type 1 Bright also writes `c[-11]` | VERIFIED |
| Context base of the probe's synth row is `c[0] = 0xB243A`: all 39 type words of both types equal the port's at colour Normal | VERIFIED |
| Synth units 0 and 6 and organ unit 3 write the same colour words at the same offsets | VERIFIED (run) |
| The colour stays across a `kRvbType` 0 / 1 change, and Normal writes the type words back | VERIFIED (run) |
| Port equals the oracle word for word (40-bit path, noise, 3000 calls, 4 type and colour cases); the `f32` path is at 91 to 96 dB SNR | VERIFIED |

The words are in [data/fx-reverb-spring-probe.csv](data/fx-reverb-spring-probe.csv) (captured for [reverb-leftovers](reverb-leftovers.md)); `tools/fx_rvbcore_gen.py` turns the difference against the type words into `COLOUR_WORDS`.

## 2. What it does

Impulse response of the ported routine, mean energy per band against Normal (amount 127, first 2 s):

| Type, colour | 80 to 300 Hz | 0.5 to 2 kHz | 4 to 12 kHz | total |
|---|---|---|---|---|
| 0 Dark | -0.1 dB | -4.4 dB | -6.5 dB | -3.9 dB |
| 0 Bright | +0.1 dB | +4.6 dB | +6.2 dB | +4.8 dB |
| 1 Dark | -0.1 dB | -3.2 dB | -4.8 dB | -3.9 dB |
| 1 Bright | +0.4 dB | +8.2 dB | +10.6 dB | +9.7 dB |

## Implications

- `FirmwareFx::spring_color` (`--fx-spring-color`, off by default) runs these words. With it off the Spring reverbs stay Normal for every colour, as before.
- Factory programs with Dark or Bright on a Spring reverb: up to 14 ([fx-native-census](fx-native-census.md)).

## Follow-ups

- A default flip needs the D22 / D136 guard run and an owner decision.

## Reproduce

```bash
python tools/fx_rvbcore_gen.py
python tools/fx_rvbcore_golden.py DIR/core2_sram.bin > crates/nord-core/src/fx/tests_fw_rvb_golden_data.rs
cargo test -p nord-core --lib fw_rvb
```
