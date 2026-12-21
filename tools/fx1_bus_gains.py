#!/usr/bin/env python3
"""Gain of every FX Core1 input bus, with the per-bus words the ARM writes, on `sharc-org`.

`docs/research/fx1-stage-gains.md`. `fx_input_path.py` measured the image state, where every
per-bus record at `DM(0xC2780 + 15 i)` holds 1.0. The ARM boot writes other targets into records
0..9 (read from the boot log, `ROW_TARGETS`), and two records share each bus, so the bus gain is
their product. This pokes a constant on one input pair per run and reads the bus and the master
output `DM(0xC04D8)`, once with the image rows and once with the ARM rows.

    python tools/fx1_bus_gains.py target/lle_img/FX/core1_sram.bin
    python tools/fx1_bus_gains.py - --boot-log target/bulk/boot_log.jsonl   # the ARM's row words

Needs `cargo build --release -p nord-sharc`. Prints derived numbers only (D20, D128).
"""

from __future__ import annotations

import argparse
import json
import math
import sys

import fx_input_path as fip

ROW_BASE = 0xC2780
ROW_STRIDE = 15
# VERIFIED (ARM boot log of six factory programs, `tools/arm_bulk_tables.py capture --eeprom`,
# words `+1` / `+2` of FX core 1 records 0..9; record 7 is scaled by a layer fader in one of them).
ROW_TARGETS = {
    0: 1.14,
    1: 1.14,
    2: 0.25,
    3: 0.25,
    4: 0.25,
    5: 2.5,
    6: 2.5,
    7: 3.25,
    8: 3.25,
    9: 3.25,
}
# VERIFIED (boot log record pointers `+0`, and runs of this tool): the two records whose input
# pointer is the same bus. The SMP B pair was not seen on its bus word `DM(0xC0478)` (reads 0); its
# output still scales by the same 2.85, so its rows are ASSUMED to be 1 and 6.
BUS_ROWS = {
    "smp_a": (0, 5),
    "smp_b": (1, 6),
    "synth_a": (2, 7),
    "synth_b": (3, 8),
    "synth_c": (4, 9),
}
# VERIFIED (run of this tool, both row states): share of each SMP pair in the master output; the
# synth buses reach it at weight 1.
SMP_MIX = {"smp_a": 0.7211, "smp_b": 0.2805}
# VERIFIED (`docs/research/piano-receiver-scale.md` s1): the master word `DM(0xB651A)`.
MASTER_GAIN = fip.bits_f32(0x3E3F1412)

# Input pair of each run: the SMP serial words, and words +0 / +8 / +16 of the first 2D block.
INPUTS = {
    "smp_a": fip.SMP_WORDS[:2],
    "smp_b": fip.SMP_WORDS[2:],
    "synth_a": (0xC01BC, 0xC01BD),
    "synth_b": (0xC01C4, 0xC01C5),
    "synth_c": (0xC01CC, 0xC01CD),
}
BUS_WORD = {
    "smp_a": 0xC0470,
    "smp_b": 0xC0478,
    "synth_a": 0xC0458,
    "synth_b": 0xC0460,
    "synth_c": 0xC0468,
}


def row_pokes(targets: dict[int, float]) -> list[tuple[int, float]]:
    """`(address, value)` of the left and right target words of each record."""
    return [(ROW_BASE + ROW_STRIDE * r + k, v) for r, v in targets.items() for k in (1, 2)]


def bus_gain(bus: str) -> float:
    """Product of the two ARM row targets of `bus` at layer fader 1.0."""
    a, b = BUS_ROWS[bus]
    return ROW_TARGETS[a] * ROW_TARGETS[b]


def dac_gain(bus: str) -> float:
    """Input float to DAC fraction: bus gain, mix weight, master word and the DAC doubling."""
    return 2.0 * bus_gain(bus) * SMP_MIX.get(bus, 1.0) * MASTER_GAIN


def db(x: float) -> float:
    return 20.0 * math.log10(abs(x))


def boot_log_rows(lines) -> dict[int, float]:
    """`{record: left target}` of records 0..9 from the lines of an ARM boot log (last write to
    FX core 1; core 2 holds other records at the same addresses)."""
    rows = {}
    for line in lines:
        if not line.strip():
            continue
        m = json.loads(line)
        record, word = divmod(int(m["dm"], 16) - ROW_BASE, ROW_STRIDE)
        if m["chip"] == "FX" and m["core"] == 1 and word == 1 and 0 <= record < 10:
            rows[record] = round(fip.bits_f32(int(m["w2"], 16)), 5)
    return rows


def format_db(x: float) -> str:
    return f"{db(x):6.2f} dB" if x else "   n/a"


def format_row(label: str, bus: float, out: float) -> str:
    return f"{label:8s} bus {bus:.4f} ({format_db(bus)})  out {out:.4f} ({format_db(out)})"


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - needs the oracle
    ap = argparse.ArgumentParser(description=__doc__.split("\n")[0])
    ap.add_argument("image", help="FX/core1_sram.bin")
    ap.add_argument("--exe", default="target/release/sharc-org")
    ap.add_argument("--passes", type=int, default=2000)
    ap.add_argument("--level", type=float, default=0.25)
    ap.add_argument("--boot-log", help="print the record targets of a boot_log.jsonl and stop")
    a = ap.parse_args(argv)
    if a.boot_log:
        with open(a.boot_log) as f:
            print(boot_log_rows(f))
        return 0
    for name, words in INPUTS.items():
        for state, extra in (("image", []), ("arm", row_pokes(ROW_TARGETS))):
            pokes = [(w, a.level) for w in words] + [(fip.MASTER_LEVEL, 1.0)] + extra
            dumps = [(BUS_WORD[name], 2), (fip.OUT_WORD, 2)]
            got = fip.run(a.exe, a.image, a.passes, pokes, dumps)
            bus = fip.bits_f32(got[BUS_WORD[name]][0]) / a.level
            out = fip.bits_f32(got[fip.OUT_WORD][0]) / a.level
            print(f"{state:5s} " + format_row(name, bus, out))
    return 0


if __name__ == "__main__":
    sys.exit(main())
