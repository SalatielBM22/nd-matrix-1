# Rotor stop positions in the ARM

- **Checked:** 2026-12-22, ARM v1.66 `bank0_CODE`.
- **Sources:** `python tools/arm_rotor_stop.py target/fw_unpacked/bank0_CODE.bin`; disassembly of `0xC0138D08`, `0xC013D028`, `0xC013D16C`, `0xC02098A4`.
- **Question:** are the names `3: Front Right` and `5: Back Right`, and the guessed 60 / 120 degree rest angles, what the firmware does?

## Findings

| Item | Result | Tag |
|---|---|---|
| Parameter | `Edt_OrgCom_kLeslieStopPreset` (id `0xDF`, values `0..7`, default 0) | VERIFIED |
| Menu text | `0xC0138D08`: value 0 is `Free`, else `%d: %s` with the name from the pointer table `0xC02C01C4` | VERIFIED |
| Names 1..6 | Front Center, Front Left, Front Right, Back Left, Back Right, Back Center | VERIFIED |
| Angle of value `p` = 1..6 | pair `(horn, rotor)` at `0xC02C01EC + 8 (p - 1)`, passed to `0xC02098A4` | VERIFIED |
| Unit | `0xC02098A4` sends each value `<< 25`, so 128 units are one turn of the `u32` phase | VERIFIED |

| p | Name | Units (horn = rotor) | From Front Center |
|---|---|---|---|
| 1 | Front Center | 56 | 0 |
| 2 | Front Left | 72 | +45 deg |
| 3 | Front Right | 40 | -45 deg |
| 4 | Back Left | 104 | +135 deg |
| 5 | Back Right | 8 | -135 deg |
| 6 | Back Center | 120 | 180 deg |

## Implications

- `STOP_ANGLE_RAD` was 0, ±60, ±120, 180 degrees (a guess from the names). It is now the firmware's 0, ±45, ±135, 180. Only renders with a chosen position change; the default is `Free`, and no program file sets the position in this engine.
- Still ASSUMED: that the hardware's Front Center equals this model's phase 0 (the firmware value is 56 in the DSP's own frame).

## Follow-ups

- Value 7 (menu string `All` follows the six names) sends no angle and is not modelled.
- How the firmware brakes toward the angle runs in the DSP; the engine's easing rates stay ASSUMED.
