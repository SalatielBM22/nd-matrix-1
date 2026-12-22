# Program Transpose in the `.ns4p` Global block

- **Checked:** 2026-12-22.
- **Sources:** ARM v1.66 program recall (`tools/arm_program_transpose.py`), factory bank RevK v1.66 (384 programs), edit parameter table (`arm-edit-params.csv`).
- **Question:** OQ64: where are `Edt_Com_kTransposeEnable` (`0xd8`) and `Edt_Com_kTransposeValue` (`0xd9`, -6..6) stored?

## Findings

| Payload bits of block `0x2C` | Field | Status |
|---|---|---|
| 30 | Transpose Enable | VERIFIED (recall) |
| 31..34 | Transpose Value, 4-bit two's complement | VERIFIED (recall) |

Recall of a patched program, value cells read back:

| Enable bit | Raw value | Recalled enable | Recalled value |
|---|---|---|---|
| 1 | 3 | 1 | +3 |
| 1 | 6 | 1 | +6 |
| 1 | 11 | 1 | -5 |
| 0 | 10 | 0 | -6 |
| 0 | 12 | 0 | -4 |

Factory bank: all 384 programs have the enable bit 0; 382 store the value 1 (the parameter's default) and 2 store 2.

## Implications

- `GlobalProgramDecoded` decodes and packs both fields.
- `Stage4Engine::firmware_program_transpose` applies the value on load when enabled. Default on since the owner OK of 2026-12-22 (`--legacy-program-transpose` opts out). Decision D1111.
- No factory program changes with the flag on, so a default flip would only affect user programs that enable Transpose.

## Follow-ups

- Proposed default flip: on. Owner decides.
- Stored values outside -6..6 are clamped by the engine (ASSUMED; the firmware's handling was not recalled).
