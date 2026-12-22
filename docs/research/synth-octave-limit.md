# Synth Octave Shift limit

- **Checked:** 2026-12-22
- **Sources (local, never committed):** ARM image v1.66 in the Unicorn harness, factory program `J3 Soul Lead` with the layer A octave field patched; `tools/arm_dsp_capture.py`, `tools/arm_edit_capture.py`.
- **Question:** OQ79: how far does the firmware shift a Synth layer?

## Method

The 4-bit octave of layer A (`.ns4p` synth block, layer base + 62) was set to -6, -3, -2, 0, 1, 2, 3, 6. Each file was recalled and keys 36, 60, 84 were played (`arm_dsp_capture.py one`). The ARM message streams were compared with octave 0.

## Findings

| Finding | Evidence | Tag |
|---|---|---|
| Only the key words change, 12 messages | 15,439 messages per run | VERIFIED (run) |
| Key word `DM(0xC1DCC)` upper bits read -24 for -6, -3, -2; +12 for 1; +24 for 2, 3, 6 (key 60: `0x0be8....`, `0x0b0c....`, `0x0b18....`) | captured words | VERIFIED (run) |
| The panel edit `Edt_Syn_kOctaveShift` (integer value cell) moves the zone words `DM(0xE0030)` and `DM(0xE0032)` by 12 per step up to 2 steps either way, range -6..6 | `arm_edit_capture.apply_value` over all values | VERIFIED (run) |

Limits: the keyboard is not split in either run, so the per-zone limit of a split program is not measured. The KB Zone edit was silent in that state. Value -1 was not run on the key path.

## Implications

- The firmware limit is +/-2 where the engine allows +/-3. Program files store -2..=2, so program loads are unaffected; only panel or host values of +/-3 differ.
- `--synth-octave-limit` (`SynthLayer::octave_fw_limit`). Default unchanged.

## Follow-ups

- Repeat on a split program with a narrow zone (OQ79 remainder).
