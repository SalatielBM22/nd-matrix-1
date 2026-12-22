#!/usr/bin/env python3
"""Does the stored synth resonance field reach the firmware as the knob? (OQ46 b).

Boots the ARM (OS v1.66) with a program in the Store record, hooks the synth apply case of
`kFltRes` and compares the integer it receives for layers A / B / C with the 7 bit field of the
file (sound base + 252).

    uv run --with unicorn --with capstone python tools/synth_res_recall.py \
        target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin \
        --eeprom target/oled/eeprom.bin --csv docs/research/data/synth-res-recall.csv PROG.ns4p...
"""

from __future__ import annotations

import argparse
import sys
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parent))

import ns4_synth_fields as sf

# VERIFIED (run, this tool): entry of the `kFltRes` case of the synth apply switch, `r2` = value
# cell (Q16.16), `r0` = the synth layer object.
RES_CASE = 0xC001798C
# VERIFIED (run): objects of synth layers A, B, C (`synth_knob_words.LAYER_STRIP_OBJECTS` - 0x68).
LAYER_OBJECTS = (0x90682C80, 0x9068A090, 0x9068D3D0)
RES_BIT, RES_BITS = 252, 7
CSV_HEADER = "program,layer,stored,recalled"


def stored_resonance(raw: bytes, layer: int) -> int:
    """The 7 bit resonance field of synth `layer` in a `.ns4p` file."""
    at = sf.NS4P_SYNTH_OFFSET * 8 + sf.SOUND_BASES[layer] + RES_BIT
    return int.from_bytes(raw, "big") >> (len(raw) * 8 - at - RES_BITS) & ((1 << RES_BITS) - 1)


def cell_knob(cell: int) -> int:
    """Integer knob of a Q16.16 value cell."""
    return ((cell + 0x8000) & 0xFFFFFFFF) >> 16


def rows_of(name: str, raw: bytes, seen: dict[int, int]) -> list[tuple[str, int, int, int]]:
    """`(program, layer, stored, recalled)` for every layer the recall applied."""
    return [(name, layer, stored_resonance(raw, layer), k) for layer, k in sorted(seen.items())]


def recall_one(job: tuple[str, str, str, str]) -> dict[int, int]:  # pragma: no cover
    """`{layer: knob}` of the last resonance apply per layer during one program recall."""
    import arm_dsp_capture as cap
    import arm_keydown as kd
    import arm_program_load as apl
    import arm_screens as sc
    import unicorn

    code, sram, eeprom, program = job
    path = Path(program)
    session = sc.Session(Path(code), Path(sram))
    session.load_eeproms(
        apl.build_image(Path(eeprom).read_bytes(), path.read_bytes(), path.stem[:23])
    )
    kd.install_board_present(session.emu)
    emu = session.emu
    seen: dict[int, int] = {}

    def on_case(_uc, _address, _size, _data) -> None:  # noqa: ANN001
        if emu.reg(0) in LAYER_OBJECTS:  # the last call wins: the recall follows the init
            seen[LAYER_OBJECTS.index(emu.reg(0))] = cell_knob(emu.read32(emu.reg(2)))

    emu.uc.hook_add(unicorn.UC_HOOK_CODE, on_case, begin=RES_CASE, end=RES_CASE)
    session.boot()
    rig = kd.Rig(emu, kd.Uart2().install(emu))
    emu.install_dsp_ports()
    cap.run_phase(rig, cap.LOAD_TICKS, "load")
    return seen


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - needs local firmware
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("code", type=Path)
    ap.add_argument("sram", type=Path)
    ap.add_argument("programs", type=Path, nargs="+")
    ap.add_argument("--eeprom", type=Path, required=True)
    ap.add_argument("--csv", type=Path)
    ap.add_argument("--jobs", type=int, default=4)
    ns = ap.parse_args(argv)
    jobs = [(str(ns.code), str(ns.sram), str(ns.eeprom), str(p)) for p in ns.programs]
    with ProcessPoolExecutor(ns.jobs) as pool:
        results = list(pool.map(recall_one, jobs))
    rows = [
        r for p, seen in zip(ns.programs, results, strict=True)
        for r in rows_of(p.stem, p.read_bytes(), seen)
    ]  # fmt: skip
    if ns.csv:
        text = "".join(f"{n},{layer},{s},{k}\n" for n, layer, s, k in rows)
        ns.csv.write_text(CSV_HEADER + "\n" + text, encoding="utf-8")
    bad = sum(s != k for _, _, s, k in rows)
    print(f"{len(ns.programs)} programs, {len(rows)} layers, {bad} mismatches")
    return 1 if bad else 0


if __name__ == "__main__":
    sys.exit(main())
