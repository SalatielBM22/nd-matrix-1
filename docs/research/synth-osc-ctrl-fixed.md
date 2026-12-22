# Osc Ctrl on WAVE and PURE pulse waves

- **Checked:** 2026-12-22
- **Sources (local, never committed):** ORG core 2 SRAM image (v1.66), `sharc-disasm`; committed: [data/synth-p-words.csv](data/synth-p-words.csv), [data/synth-edit-messages.csv](data/synth-edit-messages.csv).
- **Question:** OQ67: does the firmware use the stored Osc Ctrl of a WAVE or PURE pulse layer?

## Findings

| Finding | Evidence | Tag |
|---|---|---|
| An `kOscCtrl` edit writes one word, `-0.5 + v / 127` to `DM(0xE02EE)` (layers B, C: `0xE030E`, `0xE032E`) | `synth-edit-messages.csv` | VERIFIED (run) |
| It becomes the spread word `s5`, which a stage reads as `DM(-5, I2)` | [synth-stage-models-6](synth-stage-models-6.md) s1 | VERIFIED (poke probe) |
| WAVE stage `0x1247B6` does not read `DM(-5, I2)`: frame offsets used are -32..-19, -13..-7, -3, -1 | `sharc-disasm core2_sram.bin 0x248F6C 0x24930A` | VERIFIED (listing) |
| PURE pulse stage `0x121B99` does not read it either (-32..-19, -13..-7); its helper `0x1250C9` reads no memory | `sharc-disasm core2_sram.bin 0x243732 0x2438A8`, `0x24A192 0x24A230` | VERIFIED (listing) |
| The pulse width word `DM(0xC15AE)` is written per wave type: 0.5, 0.333, 0.1 (Q31) | `synth-p-words.csv`, types 3, 4, 5 | VERIFIED (run) |

Not done: the ARM recall stream does not carry `kOscCtrl` in the harness (a SUPER program gave the same stream at 0 and 127), so a whole-program comparison proves nothing and was discarded. The per-pass setup was not searched for a second write of `0xC15AE`. The link `DM(0xE02EE)` to `DM(0xC271A)` is still the one marked ASSUMED in `synth/p_stage_words.rs`.

## Implications

- `--synth-fixed-osc-ctrl` (`SynthLayer::osc_ctrl_fixed`): WAVE sounds play position 0 and PURE pulses keep their table width under the Osc Ctrl knob, morph, LFO and oscillator envelope (an explicit panel pulse width edit wins). Stored bits are untouched. Default unchanged.
- Factory bank: 6 of 15 WAVE layers store a non-zero Osc Ctrl ([sample-style-chunk](sample-style-chunk.md) s7), so only WAVE programs change there.

## Follow-ups

- Owner: listen and decide the default flip.
