#!/usr/bin/env python3
"""Sample rate of each FX unit, from the ARM delay time method `0xC01FF70C` (OS v1.66).

The method takes the delay time in units of 1/128 DSP frame and turns it into a sample count,
`arg >> 7` when the delay object's first byte is set and `arg >> 6` when it is clear. This probe
sets the same `kDlyRateClkDiv` on a synth, an organ and a piano unit, hooks the method and prints
the flag, the argument and the sample count of each (`docs/research/fx-unit-rates.md`). Needs the
local ARM images and `unicorn`; only derived numbers are printed.

    uv run --with unicorn python tools/fx_delay_unit_rate.py
"""

from __future__ import annotations

import sys
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parent))

#: VERIFIED (run): entry of the delay time method, OS v1.66.
TIME_METHOD = 0xC01F_F70C
#: unit index -> engine type whose chain it runs
UNITS = {0: "synth", 1: "synth", 3: "organ", 4: "piano"}
#: the method's time argument per millisecond: the pool constant `5555.4993`, `128 F / 1000`
ARG_PER_MS = 5555.4993
#: `kDlyRateClkDiv` values probed
VALUES = (2000, 8192)


def samples(arg: int, flag: int) -> int:
    """The sample count the method computes from its argument and the object's flag byte."""
    return arg >> (7 if flag else 6)


def rate_hz(arg: int, flag: int) -> float:
    """Samples a second of the unit's line: the sample count over the time it stands for."""
    return samples(arg, flag) * 1000.0 * ARG_PER_MS / arg


def main() -> int:  # pragma: no cover - needs the firmware
    import arm_edit_capture as cap
    import arm_steady as ast
    import fx_clients as fc
    from unicorn import UC_HOOK_CODE
    from unicorn.arm_const import UC_ARM_REG_R0, UC_ARM_REG_R1

    root = Path(__file__).resolve().parents[1]
    emu, blob = fc.fx_snapshot(
        root / "target/fw_unpacked/bank0_CODE.bin",
        root / "target/fw_unpacked/bank0_SRAM.bin",
        root / "target/settled.snap",
    )
    table = root / "docs/research/arm-edit-params.csv"
    markers = {p.name: p.edit_id for p in cap.load_params(table, ".") if p.name in fc.KIND_MARKERS}
    units = {u.index: u for u in fc.find_units(emu, markers)}
    params = {p.name: p for p in cap.load_params(table, "kDly")}
    hits: list[tuple[int, int]] = []

    def hook(uc, _address, _size, _user) -> None:
        flag = uc.mem_read(uc.reg_read(UC_ARM_REG_R0), 1)[0]
        hits.append((flag, uc.reg_read(UC_ARM_REG_R1)))

    for value in VALUES:
        seen: dict[int, tuple[int, int]] = {}
        for index in UNITS:
            ast.restore(emu, blob)
            emu.install_dsp_ports()
            emu.uc.hook_add(UC_HOOK_CODE, hook, begin=TIME_METHOD, end=TIME_METHOD)
            for name, v in (("kDlyEnable", 1), ("kDlyClkEnable", 0), ("kDlyRateClkDiv", value)):
                hits.clear()
                p = params["Edt_Effects_" + name]
                cap.apply_value(emu, units[index].address, p.edit_id, fc.cell_word(p, v), 2_000_000)
            if not hits:
                print(f"FAIL unit {index}: the time method did not run")
                return 1
            seen[index] = hits[-1]
        for index, (flag, arg) in seen.items():
            print(
                f"kDlyRateClkDiv {value} unit {index:2} ({UNITS[index]:5}): flag {flag} "
                f"arg {arg} samples {samples(arg, flag)} rate {rate_hz(arg, flag):.0f} Hz"
            )
    return 0


if __name__ == "__main__":  # pragma: no cover
    raise SystemExit(main())
