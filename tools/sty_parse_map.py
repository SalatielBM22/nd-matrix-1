#!/usr/bin/env python3
"""Where each byte of an `.nsmp4` `\\0sty` payload lands in the ARM sample object (OQ77).

Runs the real sample loader (OS v1.66, `arm_sample_probe`) on a factory sample whose `sty` payload
is all zeros, then once per payload byte with only that byte set, and reads the `0x17C` byte struct
the parser copies to the sample object at `+0xFC`. Nothing from the backup is written to disk.

    uv run --with unicorn --with capstone python tools/sty_parse_map.py \\
        target/fw_unpacked/bank0_CODE.bin target/fw_unpacked/bank0_SRAM.bin \\
        --cache target/settled.snap --ns4b FACTORY.ns4b --member "Samp Lib/...nsmp4" \\
        --csv docs/research/data/sty-parse-map.csv
"""

from __future__ import annotations

import argparse
import sys
import zipfile
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path

if __package__ in (None, ""):
    sys.path.insert(0, str(Path(__file__).resolve().parent))

# VERIFIED (run, this tool): the parser's final copy (`memcpy(object + 0xFC, struct, 0x17C)` at
# `0xC01D2988`); `r1` is the parsed struct.
COPY_CALL, STRUCT_LEN, OBJECT_OFFSET = 0xC01D2988, 0x17C, 0xFC
PROBE_VALUE = 0x55
CSV_HEADER = "sty_byte,object_offset,stored"


def changed_fields(base: bytes, probe: bytes) -> list[tuple[int, bytes]]:
    """`(object offset, new bytes)` of every 32-bit struct word that differs from the baseline."""
    return [
        (OBJECT_OFFSET + i, probe[i : i + 4])
        for i in range(0, len(base), 4)
        if base[i : i + 4] != probe[i : i + 4]
    ]


def payload(length: int, byte: int | None) -> bytes:
    """All-zero `sty` payload, with `byte` (if any) set to `PROBE_VALUE`."""
    out = bytearray(length)
    if byte is not None:
        out[byte] = PROBE_VALUE
    return bytes(out)


def parse_one(job: tuple) -> bytes:  # pragma: no cover - needs local firmware
    """Parsed struct of one load with `sty` byte `job[-1]` set."""
    import arm_keydown as kd
    import arm_sample_probe as sp
    import unicorn

    code, sram, cache, ns4b, member, byte = job
    with zipfile.ZipFile(ns4b) as archive:
        data = archive.read(member)
    sty = next(c for c in sp.chunks(data) if c.tag == "sty")
    data = data[: sty.start] + payload(sty.length, byte) + data[sty.start + sty.length :]
    rig = kd.build_rig(Path(code), Path(sram), Path(cache))
    emu = rig.emu
    sp.serve_sample(emu, sp.sample_device_image(data, "probe"))
    got: list[bytes] = []
    emu.uc.hook_add(
        unicorn.UC_HOOK_CODE,
        lambda uc, _a, _s, _d: got.append(bytes(uc.mem_read(emu.reg(1), STRUCT_LEN))),
        begin=COPY_CALL,
        end=COPY_CALL,
    )
    if sp.load_sample(emu) != 0 or len(got) != 1:
        raise SystemExit(f"loader failed for byte {byte}")
    return got[0]


def main(argv: list[str] | None = None) -> int:  # pragma: no cover - needs local firmware
    import arm_sample_probe as sp

    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("code", type=Path)
    ap.add_argument("sram", type=Path)
    ap.add_argument("--cache", type=Path, required=True)
    ap.add_argument("--ns4b", type=Path, required=True)
    ap.add_argument("--member", required=True)
    ap.add_argument("--csv", type=Path, required=True)
    ap.add_argument("--jobs", type=int, default=4)
    ns = ap.parse_args(argv)
    with zipfile.ZipFile(ns.ns4b) as archive:
        data = archive.read(ns.member)
    length = next(c for c in sp.chunks(data) if c.tag == "sty").length
    fixed = tuple(str(p) for p in (ns.code, ns.sram, ns.cache, ns.ns4b)) + (ns.member,)
    with ProcessPoolExecutor(ns.jobs) as pool:
        base, *probes = pool.map(parse_one, [(*fixed, b) for b in (None, *range(length))])
    rows = [
        f"{byte},{offset:#x},{stored.hex()}\n"
        for byte, probe in enumerate(probes)
        for offset, stored in changed_fields(base, probe)
    ]
    ns.csv.write_text(CSV_HEADER + "\n" + "".join(rows), encoding="utf-8")
    print(f"{length} bytes, {len(rows)} rows")
    return 0


if __name__ == "__main__":
    sys.exit(main())
