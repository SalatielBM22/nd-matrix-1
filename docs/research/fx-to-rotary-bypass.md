# Amp type 7 To Rotary: opt-in drive bypass (`--fx-to-rotary-bypass`)

- **Checked:** 2026-12-22
- **Sources:** [lle-leslie-amp-compare](lle-leslie-amp-compare.md) (D356 rows `fx_to_rotary_d0` / `_d05`), [amp-types-789](amp-types-789.md) (D195), `fx/fw_amp_types.rs` (`type_for(ToRotary) == None`), `crates/nord-tools/src/bin/leslie_amp_compare`. No firmware bytes are committed (D20, D128).
- **Question:** the native amp type 7 `To Rotary` jumps +9.2 dB when the amp drive goes 0 to 0.5 (D356). The firmware type switch installs no drive stage for type 7. Should the engine drive run there?

Tags follow `.agents/rules/provenance-in-code.md`.

## 1. Result

| Item | Result | Tag |
|---|---|---|
| Firmware side | recall of type 7 and type 0 writes identical PNO core 1 words; the Leslie-family chain rows are installed, no drive stage words (`type_for(ToRotary) == None`) | VERIFIED (D148, D195) |
| Native default | the engine tanh drive runs on a `To Rotary` layer: RMS -22.81 dB at drive 0, -13.62 dB at drive 0.5 (**+9.19 dB**) | VERIFIED (run) |
| Opt-in `to_rotary_no_drive` | the engine drive is skipped on type 7 only: drive 0.5 reads -22.81 dB, **0.00 dB** from drive 0, every band equal to the drive 0 row | VERIFIED (run, test `to_rotary_bypass_skips_the_engine_drive_only_on_type_7`) |
| Does the hardware drive knob act under type 7 | unconfirmed; the rotary has its own `rotary_drive` | ASSUMED |

```bash
cargo build --release -p nord-tools --bin leslie_amp_compare
./target/release/leslie_amp_compare | grep fx_to_rotary
NS4_TR=bypass ./target/release/leslie_amp_compare | grep fx_to_rotary
```

## 2. Implications

Default off (D22, D136); the default render does not move. The flag removes a gain jump that the firmware evidence does not support; a hardware clip with the amp drive up on type 7 would settle the ASSUMED part.

## 3. Follow-ups

- Hardware or LLE check of the amp drive on a type 7 layer.
- Twin amp against `fw_amp_stage` (-10.1 dB in 2 to 8 kHz, D356) and the organ unit EQ remain open.
