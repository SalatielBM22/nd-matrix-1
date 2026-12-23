# Accent of an arpeggiator step

- **Checked:** 2026-12-22, OS v1.66.
- **Sources:** `bank0_CODE.bin` (listener `0xC0123A18`), `tools/arm_arp_accent.py` on the booted firmware with the factory program "Rudiments" (pattern `EEE.E.EEE.E.`, accent `>.....>.....`, layer A Poly, layer B Arp, Master Clock sync), [data/arp-accent.csv](data/arp-accent.csv).
- **Question:** what does an accented step add ([synth-arp-patterns](synth-arp-patterns.md) section 9.5 left the `0x38` argument untraced)?

## Result

The accent adds `0x38` (56) to the key byte `g` that the velocity curve gives, saturating at 127. Byte 1 of the key word is `0x80 + g` (`synth/key_velocity.rs`).

| Velocity | `g`, plain step | `g`, accented step | Tag |
|---|---|---|---|
| 20 | 4 | 60 | VERIFIED (run) |
| 70 | 41 | 97 | VERIFIED (run) |
| 100 | 98 | 127 (saturated) | VERIFIED (run) |
| 127 | 127 | 127 | VERIFIED (run) |

- The listener passes `0x38` when the event has `acc == 1` (`moveq r2, #0x38` at `0xC0123AEC`, VERIFIED, code).
- The first note after the key press goes out with the plain `g` although its event says accented, at all four velocities. Why is not traced; it may come from the way the harness starts the clock. The engine does not copy it.
- Accent works in Poly and Arp mode (the two layers). Gate mode was not run.
- `g` only reaches what reads the velocity, so an accent is audible only with Amp or Filter velocity on, as the manual says (p.37).

## In the engine

Opt-in `--synth-arp-accent-law` (`SynthLayer::arp_accent_law`). The engine carries MIDI velocities, so it takes the lowest velocity whose `g` reaches the target: up to 2 steps of `g` high (test `the_accent_law_reaches_the_firmware_key_byte`). The default stays the `ASSUMED` +32 on the MIDI velocity.

`g` of an accented step (computed from the curve table):

| Velocity | Plain | Default (+32 velocity) | Firmware |
|---|---|---|---|
| 1 | 0 | 8 | 56 |
| 20 | 4 | 20 | 60 |
| 40 | 12 | 45 | 68 |
| 64 | 32 | 89 | 88 |
| 70 | 41 | 102 | 97 |
| 100 | 98 | 127 | 127 |

## Implications

The default accent is much weaker than the hardware's at low velocities, about the same from 64 to 90, and equal once both saturate.

## Follow-ups

- Default flip: needs the owner's decision (D22).
- The first note after the key press: check on the hardware.
