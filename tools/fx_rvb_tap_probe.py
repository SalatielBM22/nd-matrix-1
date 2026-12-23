#!/usr/bin/env python3
"""Reverb type words with the ring length fields of the reverb record set (tap word origin, type 6).

The ARM computes the tap words of a `kRvbType` block in `0xC020FECC` (soft float) from the
reverb record `[obj + 0x34]` and `[obj + 0x38]`, the two line lengths the module install sets. The
booted-ARM harness never runs that install, so both fields are 0, a float division by zero gives
`-inf` and the block is saturated (`0x80000000`, `0x7FFFFFFE`, `0xFFFFFFFE`). This probe writes
both fields at the entry of the routine and records the DSP words of the type switch.

    uv run --with unicorn --with capstone python tools/fx_rvb_tap_probe.py CODE.bin SRAM.bin \
        --cache target/settled.snap --out docs/research/data/fx-reverb-tapprobe.csv

Evidence and limits: `docs/research/reverb-leftovers.md`.
"""

from __future__ import annotations

import argparse
import csv
import sys
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parent))

#: VERIFIED (disassembly): entry of the tap generator, first instruction after the `push`.
GENERATOR_PC = 0xC020FED0
#: Offsets of the two line length fields read as `[r8 + 0x34]` and `[r8 + 0x38]`.
FIELD_A, FIELD_B = 0x34, 0x38
#: EMPIRICAL: any `FIELD_B` of 0xA000 or more (0x5000 for types 2 to 4) gives the same 23 words
#: of each captured type block; 0x14000 is inside that plateau.
RING_A, RING_B = 0x5000, 0x14000
#: The synth unit whose reverb row is core 2 row 0 (`fx_rvb_color_capture.UNIT`).
UNIT = 6
FIELDS = ["type", "color", "core", "dm_word", "word"]
#: Words of the type block that are taps or lengths; the rest of it are list pointer words.
TAP_RANGE = (0x94384, 0x9438D)


def pre_type(rvb_type: int) -> int:
    """A type different from `rvb_type`, applied first so the type handler runs."""
    return 3 if rvb_type != 3 else 4


def last_words(messages) -> dict[tuple[int, int], int]:  # noqa: ANN001
    """The last word per `(core, dm_word)` of a message list (fields `core`, `dm_word`, `word2`)."""
    return {(m.core, m.dm_word): m.word2 for m in messages}


def diff_words(a: dict[int, int], b: dict[int, int]) -> dict[int, tuple[int | None, int | None]]:
    """Addresses whose word differs (or is missing) between two captures, as `(a, b)`."""
    return {k: (a.get(k), b.get(k)) for k in sorted(set(a) | set(b)) if a.get(k) != b.get(k)}


def read_rows(path: Path, color: int = 0) -> dict[int, dict[int, int]]:
    """`{type: {dm_word: word}}` of a probe CSV for one colour (core 2 only)."""
    out: dict[int, dict[int, int]] = {}
    with path.open(encoding="utf-8", newline="") as fh:
        for r in csv.DictReader(fh):
            if int(r["color"]) == color:
                out.setdefault(int(r["type"]), {})[int(r["dm_word"], 16)] = int(r["word"], 16)
    return out


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - needs the firmware
    import arm_edit_capture as cap
    import arm_steady as ast
    import fx_clients as fc

    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawTextHelpFormatter)
    ap.add_argument("image", type=Path)
    ap.add_argument("sram", type=Path)
    ap.add_argument("--cache", type=Path)
    ap.add_argument("--params", type=Path, default=Path("docs/research/arm-edit-params.csv"))
    ap.add_argument("--types", default="2,3,4,5,6,7,8,9,10,11")
    ap.add_argument("--colors", default="0,1,2")
    ap.add_argument("--window", type=int, default=20_000_000)
    ap.add_argument("--no-poke", action="store_true", help="leave both fields at 0 (the harness)")
    ap.add_argument("--ring-a", type=lambda v: int(v, 0), default=RING_A, help="[obj+0x34]")
    ap.add_argument("--ring-b", type=lambda v: int(v, 0), default=RING_B, help="[obj+0x38]")
    ap.add_argument("--out", type=Path, required=True)
    ns = ap.parse_args(argv)
    emu, blob = fc.fx_snapshot(ns.image, ns.sram, ns.cache)
    allp = cap.load_params(ns.params, ".")
    markers = {p.name: p.edit_id for p in allp if p.name in fc.KIND_MARKERS}
    unit = next(u for u in fc.find_units(emu, markers) if u.index == UNIT)
    by = {p.name: p for p in cap.load_params(ns.params, fc.DEFAULT_FILTER)}
    tp, cp = by["Edt_Effects_kRvbType"], by["Edt_Effects_kRvbColor"]

    def poke(_uc, _address, _size, _user) -> None:  # noqa: ANN001
        obj = emu.reg(0)
        emu.write32(obj + FIELD_A, ns.ring_a)
        emu.write32(obj + FIELD_B, ns.ring_b)

    if not ns.no_poke:
        emu.uc.hook_add(4, poke, begin=GENERATOR_PC, end=GENERATOR_PC)  # 4 = UC_HOOK_CODE
    rows = []
    for t in (int(x) for x in ns.types.split(",")):
        for color in (int(x) for x in ns.colors.split(",")):
            ast.restore(emu, blob)
            emu.install_dsp_ports()
            cap.apply_value(emu, unit.address, tp.edit_id, pre_type(t), ns.window)
            during, later, _ = cap.apply_value(emu, unit.address, tp.edit_id, t, ns.window)
            if color:
                during, later, _ = cap.apply_value(emu, unit.address, cp.edit_id, color, ns.window)
            words = last_words(during + later)
            rows += [
                {"type": t, "color": color, "core": c, "dm_word": f"{a:#x}", "word": f"{w:#010x}"}
                for (c, a), w in sorted(words.items())
            ]
            print(t, color, len(words), flush=True)
    with ns.out.open("w", encoding="utf-8", newline="") as fh:
        w = csv.DictWriter(fh, fieldnames=FIELDS)
        w.writeheader()
        w.writerows(rows)
    return 0


if __name__ == "__main__":
    sys.exit(main())
