#!/usr/bin/env python3
"""What the ARM does with the parsed `\\0sty` fields of a sample (OQ77).

`sty_parse_map.py` shows where each `sty` byte lands in the sample object. This tool calls the
routine that applies the parsed struct (`object + 0xFC`) to a synth layer (`0xC01C1ACC`, OS v1.66),
changes one struct field at a time, records the words it writes into the layer parameter block
(`layer + 0x238`) and fits each destination to a conversion law. The routine ends in a virtual call
that faults in this direct invocation; only the writes before it are used.

    uv run --with unicorn --with capstone python tools/sty_apply_map.py \\
        target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin \\
        --cache target/settled.snap --ns4b FACTORY.ns4b --member "Samp Lib/...nsmp4" \\
        --csv docs/research/data/sty-apply-map.csv
"""

from __future__ import annotations

import argparse
import struct
import sys
import zipfile
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parent))

# VERIFIED (run, this tool): the apply routine, its first argument `layer + 0x238`, the synth layer
# A object of the settled state, and the struct inside the sample object.
APPLY, BLOCK, LAYER, STRUCT, STRUCT_LEN = 0xC01C1ACC, 0x238, 0x90682C80, 0xFC, 0x17C
BYTE_PROBES, WORD_PROBES = (1, 64, 100, 127), (10, 1000, 2000)
CSV_HEADER = "struct_offset,sty_byte,value,dest_offset,word,law"
FIT_TOLERANCE = 1e-6


def sty_byte(offset: int) -> int | None:
    """`sty` payload byte that fills the parsed struct at `offset` (`sty_parse_map.py`)."""
    if offset == 0x54:
        return 0
    if 0x5C <= offset <= 0x100:
        return (offset - 0x5C) // 4 + 1
    if 0x104 <= offset <= 0x124:  # three big-endian words per group, stored field by group
        field, group = divmod((offset - 0x104) // 4, 3)
        return 43 + 12 * group + 4 * field
    if 0x128 <= offset <= 0x148:
        return (offset - 0x128) // 4 + 79
    return {0x14C: 88, 0x150: 89, 0x154: 90}.get(offset)


def is_word_field(offset: int) -> bool:
    """The nine big-endian `u32` fields."""
    return 0x104 <= offset <= 0x124


def as_float(word: int) -> float:
    return struct.unpack("<f", struct.pack("<I", word & 0xFFFFFFFF))[0]


LAWS = (
    ("n", lambda n, w: w == n),
    ("(n-64)<<24", lambda n, w: w == ((n - 64) << 24) & 0xFFFFFFFF),
    ("float n", lambda n, w: abs(as_float(w) - n) <= FIT_TOLERANCE * max(1, n)),
    ("float n/10", lambda n, w: abs(as_float(w) - n / 10) <= FIT_TOLERANCE * max(1, n)),
    ("float n/127", lambda n, w: abs(as_float(w) - n / 127) <= FIT_TOLERANCE),
    ("n+1", lambda n, w: w == n + 1),
    ("flag n!=0", lambda n, w: w == int(n != 0)),
    ("flag n==127", lambda n, w: w == int(n == 127)),
    ("flag n!=127", lambda n, w: w == int(n != 127)),
)


def fit_law(samples: list[tuple[int, int]]) -> str:
    """Name of the first law every `(field value, written word)` sample follows, else `""`."""
    for name, holds in LAWS:
        if all(holds(n, w) for n, w in samples):
            return name
    return ""


def fitted_rows(writes: dict[int, dict[int, dict[int, int]]]) -> list[str]:
    """CSV rows of `{struct offset: {value: {dest: word}}}`, destinations that vary only."""
    rows = []
    for offset, by_value in sorted(writes.items()):
        dests = {d for words in by_value.values() for d in words}
        for dest in sorted(dests):
            samples = [(n, words[dest]) for n, words in by_value.items() if dest in words]
            if len({w for _, w in samples}) < 2:
                continue
            law = fit_law(samples)
            byte = sty_byte(offset)
            rows += [
                f"{offset:#x},{'' if byte is None else byte},{n},{dest:#x},{w:#010x},{law}"
                for n, w in samples
            ]
    return rows


def probe(ns: argparse.Namespace) -> dict:  # pragma: no cover - needs local firmware
    import arm_edit_capture as ec
    import arm_keydown as kd
    import arm_sample_probe as sp
    import unicorn

    with zipfile.ZipFile(ns.ns4b) as archive:
        data = archive.read(ns.member)
    rig = kd.build_rig(ns.code, ns.sram, ns.cache)
    emu = rig.emu
    sp.serve_sample(emu, sp.sample_device_image(data, "probe"))
    objects: list[int] = []
    emu.uc.hook_add(
        unicorn.UC_HOOK_CODE,
        lambda *_: objects.append(emu.reg(0) - STRUCT),
        begin=0xC01D2988,
        end=0xC01D2988,
    )
    if sp.load_sample(emu) != 0:
        raise SystemExit("loader failed")
    sp.bind_layer(emu, 0)
    parsed = objects[0] + STRUCT
    base = bytes(emu.uc.mem_read(parsed, STRUCT_LEN))
    layer = bytes(emu.uc.mem_read(LAYER, 0x2000))
    written: dict[int, int] = {}
    read: set[int] = set()

    def on_write(_uc, _access, address, _size, value, _data) -> None:  # noqa: ANN001
        if address >= LAYER + BLOCK:
            written[address - LAYER - BLOCK] = value & 0xFFFFFFFF

    emu.uc.hook_add(unicorn.UC_HOOK_MEM_WRITE, on_write, begin=LAYER, end=LAYER + 0x1FFF)
    emu.uc.hook_add(
        unicorn.UC_HOOK_MEM_READ,
        lambda _uc, _a, address, *_: read.add(address - parsed),
        begin=parsed,
        end=parsed + STRUCT_LEN - 1,
    )

    def run(offset: int | None, value: int = 0) -> dict[int, int]:
        emu.uc.mem_write(LAYER, layer)
        emu.uc.mem_write(parsed, base)
        if offset is not None:
            emu.uc.mem_write(parsed + offset, struct.pack("<I", value))
        written.clear()
        try:
            ec.ast.call_preserving(emu, APPLY, LAYER + BLOCK, parsed, max_insns=5_000_000)
        except unicorn.UcError:
            pass  # the trailing virtual call
        return dict(written)

    run(None)
    if ns.set_field:
        offset, value = (int(x, 0) for x in ns.set_field.split("="))
        base = base[:offset] + struct.pack("<I", value) + base[offset + 4 :]
        read.clear()
        run(None)
    return {
        offset: {n: run(offset, n) for n in (WORD_PROBES if is_word_field(offset) else BYTE_PROBES)}
        for offset in sorted(read)
        if sty_byte(offset) is not None
    }


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - needs local firmware
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("code", type=Path)
    ap.add_argument("sram", type=Path)
    ap.add_argument("--cache", type=Path, required=True)
    ap.add_argument("--ns4b", type=Path, required=True)
    ap.add_argument("--member", required=True)
    ap.add_argument("--csv", type=Path, required=True)
    ap.add_argument("--set-field", help="OFFSET=VALUE set in the struct for every run (a gate)")
    ns = ap.parse_args(argv)
    writes = probe(ns)
    rows = fitted_rows(writes)
    ns.csv.write_text(CSV_HEADER + "\n" + "".join(r + "\n" for r in rows), encoding="utf-8")
    print(f"{len(writes)} fields read, {len(rows)} rows")
    return 0


if __name__ == "__main__":
    sys.exit(main())
